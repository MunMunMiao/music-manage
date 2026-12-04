#include "mm_taglib.h"

#if defined(_MSC_VER) && !defined(_CPPUNWIND)
#error "The TagLib wrapper requires C++ exception unwinding (/EHsc)"
#endif

#include <cstdlib>
#include <cstring>
#include <fstream>
#include <iterator>
#include <limits>
#include <memory>
#include <mutex>
#include <new>
#include <shared_mutex>
#include <string>
#include <utility>
#include <vector>

#ifndef _WIN32
#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>
#endif

#include <taglib/aifffile.h>
#include <taglib/apefile.h>
#include <taglib/asffile.h>
#include <taglib/audioproperties.h>
#include <taglib/dsdifffile.h>
#include <taglib/dsffile.h>
#include <taglib/fileref.h>
#include <taglib/flacfile.h>
#include <taglib/flacpicture.h>
#include <taglib/id3v2framefactory.h>
#include <taglib/id3v2header.h>
#include <taglib/id3v2tag.h>
#include <taglib/mp4coverart.h>
#include <taglib/mp4file.h>
#include <taglib/mp4itemfactory.h>
#include <taglib/mp4tag.h>
#include <taglib/mpcfile.h>
#include <taglib/mpegfile.h>
#include <taglib/mpegproperties.h>
#include <taglib/opusfile.h>
#include <taglib/shortenfile.h>
#include <taglib/shortenproperties.h>
#include <taglib/tag.h>
#include <taglib/taglib.h>
#include <taglib/tbytevector.h>
#include <taglib/tdebuglistener.h>
#include <taglib/tfile.h>
#include <taglib/tfilestream.h>
#include <taglib/tpropertymap.h>
#include <taglib/tstring.h>
#include <taglib/tstringlist.h>
#include <taglib/trueaudiofile.h>
#include <taglib/tvariant.h>
#include <taglib/vorbisfile.h>
#include <taglib/wavfile.h>
#include <taglib/wavpackfile.h>
#include <utf8.h>

using namespace TagLib;

namespace {

class SilentDebugListener final : public DebugListener {
 public:
  void printMessage(const String&) override {}
};

// TagLib 2.3.2 uses std::shared_ptr atomic reference counts on String,
// ByteVector, List and Map, std::once_flag inside MP4::ItemFactory, and
// thread_local recursion guards in ID3v2::FrameFactory. However, write paths
// (ASF::Tag::setProperties and RIFF::Info::Tag::setProperties) index static
// TagLib::Map instances via operator[] which delegates to std::map::operator[].
// Pre-warming singletons + silencing unsynchronized stderr debug output once
// and pairing std::shared_lock for independent read-only streams with
// std::unique_lock for mutating handles gives full multi-core read parallelism
// while keeping every TagLib mutation strictly serialized.
void ensure_taglib_initialized() noexcept {
  static std::once_flag once;
  static SilentDebugListener silent_listener;
  std::call_once(once, []() {
    setDebugListener(&silent_listener);
    (void)ID3v2::FrameFactory::instance();
    (void)MP4::ItemFactory::instance();
    (void)ID3v2::Tag::latin1StringHandler();
  });
}

std::shared_mutex& taglib_rw_mutex() noexcept {
  static std::shared_mutex mutex;
  return mutex;
}

}  // namespace

struct mm_taglib_file {
  std::unique_ptr<IOStream> stream;
  FileRef ref;
  bool writable;

  mm_taglib_file(std::unique_ptr<IOStream> input, AudioProperties::ReadStyle style,
                 bool is_writable)
      : stream(std::move(input)),
        ref(stream.get(), true, style),
        writable(is_writable) {}
};

namespace {

std::string sanitize_utf8(const std::string& raw) {
  if (raw.empty() || utf8::find_invalid(raw.begin(), raw.end()) == raw.end()) {
    return raw;
  }
  std::string cleaned;
  cleaned.reserve(raw.size());
  utf8::replace_invalid(raw.begin(), raw.end(), std::back_inserter(cleaned));
  return cleaned;
}

String utf8_to_taglib_string(const char* raw) {
  if (!raw || *raw == '\0') {
    return String();
  }
  const char* end = raw + std::strlen(raw);
  if (utf8::find_invalid(raw, end) == end) {
    return String(raw, String::UTF8);
  }
  std::string cleaned;
  cleaned.reserve(static_cast<size_t>(end - raw));
  utf8::replace_invalid(raw, end, std::back_inserter(cleaned));
  return String(cleaned.c_str(), String::UTF8);
}

char* duplicate_raw_bytes(const char* data, size_t size) {
  if (size == std::numeric_limits<size_t>::max()) {
    throw std::bad_alloc();
  }
  auto* out = static_cast<char*>(std::malloc(size + 1));
  if (!out) {
    throw std::bad_alloc();
  }
  if (size > 0) {
    std::memcpy(out, data, size);
  }
  out[size] = '\0';
  return out;
}

char* duplicate(const std::string& value) {
  const std::string clean = sanitize_utf8(value);
  return duplicate_raw_bytes(clean.data(), clean.size());
}

char* duplicate(const String& value) { return duplicate(value.to8Bit(true)); }

char* duplicate_noexcept(const char* value) noexcept {
  if (!value) {
    return nullptr;
  }
  const size_t length = std::strlen(value);
  if (length == std::numeric_limits<size_t>::max()) {
    return nullptr;
  }
  auto* out = static_cast<char*>(std::malloc(length + 1));
  if (!out) {
    return nullptr;
  }
  std::memcpy(out, value, length + 1);
  return out;
}

void set_error(int code, const char* text, int* status,
               char** message) noexcept {
  if (status) {
    *status = code;
  }
  if (message) {
    *message = duplicate_noexcept(text ? text : "internal TagLib error");
  }
}

void clear_outputs(int* status, char** message) noexcept {
  if (status) {
    *status = MM_TAGLIB_OK;
  }
  if (message) {
    *message = nullptr;
  }
}

// TagLib reports a null FileRef for every unreadable file. A magic-byte check
// separates "this is not an audio file" from "this is a damaged audio file".
bool has_known_magic(const unsigned char* bytes, size_t count) noexcept {
  if (!bytes || count == 0) {
    return false;
  }
  const auto starts_with = [&](const char* magic, size_t length) noexcept {
    return count >= length && std::memcmp(bytes, magic, length) == 0;
  };

  if (count >= 8 && std::memcmp(bytes + 4, "ftyp", 4) == 0) {
    return true;  // MP4/M4A
  }
  if (count >= 16) {
    static const unsigned char asf_guid[16] = {0x30, 0x26, 0xB2, 0x75, 0x8E,
                                               0x66, 0xCF, 0x11, 0xA6, 0xD9,
                                               0x00, 0xAA, 0x00, 0x62, 0xCE,
                                               0x6C};
    if (std::memcmp(bytes, asf_guid, sizeof(asf_guid)) == 0) {
      return true;  // ASF/WMA
    }
  }
  if (count >= 2 && bytes[0] == 0xFF && (bytes[1] & 0xE0) == 0xE0) {
    return true;  // MPEG audio frame without an ID3 tag
  }
  return starts_with("ID3", 3) || starts_with("fLaC", 4) ||
         starts_with("OggS", 4) || starts_with("RIFF", 4) ||
         starts_with("FORM", 4) || starts_with("MAC ", 4) ||
         starts_with("MPCK", 4) || starts_with("MP+", 3) ||
         starts_with("DSD ", 4) || starts_with("FRM8", 4) ||
         starts_with("TTA1", 4) || starts_with("ajkg", 4);
}

#ifndef _WIN32
struct FileDescriptor {
  int fd;
  ~FileDescriptor() {
    if (fd >= 0) {
      close(fd);
    }
  }
};

// Keep the original extension for FileRef's format resolver while it reads
// from the checked descriptor. FileStream owns the descriptor once opened.
class NamedFileStream final : public FileStream {
 public:
  NamedFileStream(FileDescriptor& descriptor, std::string name, bool read_only)
      : FileStream(descriptor.fd, read_only), name_(std::move(name)) {
    if (isOpen()) {
      descriptor.fd = -1;
    }
  }
  FileName name() const override { return name_.c_str(); }

 private:
  std::string name_;
};
#endif

std::unique_ptr<mm_taglib_file> open_stream_impl(
    const FileName& name, bool want_write, AudioProperties::ReadStyle style,
    int* status, char** message) {
#ifdef _WIN32
  auto stream = std::make_unique<FileStream>(name, !want_write);
  bool read_only = !want_write;
  if (!stream->isOpen() && want_write) {
    stream = std::make_unique<FileStream>(name, true);
    read_only = true;
  }
  if (!stream->isOpen()) {
    set_error(MM_TAGLIB_IO, "cannot open file for reading", status, message);
    return nullptr;
  }
  const offset_t size = stream->length();
  if (size <= 0) {
    set_error(MM_TAGLIB_CORRUPT, "file is empty", status, message);
    return nullptr;
  }
  stream->seek(0);
  const ByteVector header = stream->readBlock(16);
  const bool recognized = has_known_magic(
      reinterpret_cast<const unsigned char*>(header.data()), header.size());
  stream->seek(0);
  auto file =
      std::make_unique<mm_taglib_file>(std::move(stream), style, !read_only);
#else
  const int base_flags = O_CLOEXEC | O_NONBLOCK;
  FileDescriptor descriptor{-1};
  bool read_only = true;
  if (want_write) {
    descriptor.fd = open(name, O_RDWR | base_flags);
    if (descriptor.fd >= 0) {
      read_only = false;
    }
  }
  if (descriptor.fd < 0) {
    descriptor.fd = open(name, O_RDONLY | base_flags);
    read_only = true;
  }
  struct stat info {};
  if (descriptor.fd < 0 || fstat(descriptor.fd, &info) != 0 ||
      !S_ISREG(info.st_mode)) {
    set_error(MM_TAGLIB_IO, "cannot open a regular audio file", status, message);
    return nullptr;
  }
  if (info.st_size == 0) {
    set_error(MM_TAGLIB_CORRUPT, "file is empty", status, message);
    return nullptr;
  }
  auto stream = std::make_unique<NamedFileStream>(descriptor, name, read_only);
  if (!stream->isOpen()) {
    set_error(MM_TAGLIB_IO, "cannot open audio file stream", status, message);
    return nullptr;
  }
  const ByteVector header = stream->readBlock(16);
  const bool recognized = has_known_magic(
      reinterpret_cast<const unsigned char*>(header.data()), header.size());
  stream->seek(0);
  auto file =
      std::make_unique<mm_taglib_file>(std::move(stream), style, !read_only);
#endif
  // The extension-based resolver accepts any file for a known extension, so
  // validity alone is not enough: a real audio stream must have been parsed.
  const AudioProperties* audio =
      file->ref.isNull() ? nullptr : file->ref.audioProperties();
  if (!audio || audio->sampleRate() <= 0 || audio->channels() <= 0) {
    if (recognized) {
      set_error(MM_TAGLIB_CORRUPT, "the file has no readable audio stream",
                status, message);
    } else {
      set_error(MM_TAGLIB_UNSUPPORTED, "unrecognized or unsupported audio format",
                status, message);
    }
    return nullptr;
  }
  return file;
}

void fill_properties(mm_taglib_metadata* metadata, const PropertyMap& source) {
  metadata->property_count = source.size();
  if (metadata->property_count == 0) {
    return;
  }
  metadata->properties = static_cast<mm_taglib_owned_property*>(std::calloc(
      metadata->property_count, sizeof(mm_taglib_owned_property)));
  if (!metadata->properties) {
    throw std::bad_alloc();
  }
  size_t index = 0;
  for (const auto& [key, values] : source) {
    mm_taglib_owned_property& target = metadata->properties[index++];
    target.key = duplicate(key);
    target.value_count = values.size();
    if (target.value_count == 0) {
      continue;
    }
    if (target.value_count > std::numeric_limits<unsigned int>::max()) {
      throw std::bad_alloc();
    }
    target.values =
        static_cast<char**>(std::calloc(target.value_count, sizeof(char*)));
    if (!target.values) {
      throw std::bad_alloc();
    }
    for (size_t i = 0; i < target.value_count; i++) {
      target.values[i] = duplicate(values[static_cast<unsigned int>(i)]);
    }
  }
}

void fill_pictures(mm_taglib_metadata* metadata,
                   const List<VariantMap>& source) {
  metadata->picture_count = source.size();
  if (metadata->picture_count == 0) {
    return;
  }
  metadata->pictures = static_cast<mm_taglib_picture*>(
      std::calloc(metadata->picture_count, sizeof(mm_taglib_picture)));
  if (!metadata->pictures) {
    throw std::bad_alloc();
  }
  size_t index = 0;
  for (const auto& picture : source) {
    mm_taglib_picture& target = metadata->pictures[index++];
    const ByteVector data = picture.value("data").value<ByteVector>();
    target.data_len = data.size();
    if (target.data_len > 0) {
      auto* copy = static_cast<uint8_t*>(std::malloc(target.data_len));
      if (!copy) {
        throw std::bad_alloc();
      }
      std::memcpy(copy, data.data(), target.data_len);
      target.data = copy;
    }
    target.mime_type = duplicate(picture.value("mimeType").value<String>());
    target.description =
        duplicate(picture.value("description").value<String>());
    target.picture_type =
        duplicate(picture.value("pictureType").value<String>());
  }
}

const char* mp4_cover_mime(MP4::CoverArt::Format format) noexcept {
  switch (format) {
    case MP4::CoverArt::JPEG:
      return "image/jpeg";
    case MP4::CoverArt::PNG:
      return "image/png";
    case MP4::CoverArt::GIF:
      return "image/gif";
    case MP4::CoverArt::BMP:
      return "image/bmp";
    default:
      return "";
  }
}

// Streams borrowed picture buffers directly from TagLib's CoW ByteVector
// storage into `visitor` without heap-copying multi-megabyte image payloads.
void inspect_pictures(const FileRef& ref, mm_taglib_picture_visitor visitor,
                      void* userdata) {
  if (!visitor) {
    return;
  }
  File* raw = ref.file();
  if (auto* flac = dynamic_cast<FLAC::File*>(raw)) {
    const List<FLAC::Picture*> pics = flac->pictureList();
    if (!pics.isEmpty()) {
      for (const FLAC::Picture* pic : pics) {
        if (!pic) {
          continue;
        }
        const ByteVector data = pic->data();
        const std::string mime = sanitize_utf8(pic->mimeType().to8Bit(true));
        const uint8_t* ptr =
            data.isEmpty() ? nullptr
                           : reinterpret_cast<const uint8_t*>(data.data());
        if (!visitor(userdata, ptr, data.size(), mime.c_str())) {
          return;
        }
      }
      return;
    }
  } else if (const auto* mp4 = dynamic_cast<const MP4::File*>(raw)) {
    if (const MP4::Tag* tag = mp4->tag(); tag && tag->contains("covr")) {
      const MP4::CoverArtList covers =
          tag->itemMap().value("covr").toCoverArtList();
      for (const MP4::CoverArt& cover : covers) {
        const ByteVector data = cover.data();
        const uint8_t* ptr =
            data.isEmpty() ? nullptr
                           : reinterpret_cast<const uint8_t*>(data.data());
        if (!visitor(userdata, ptr, data.size(),
                     mp4_cover_mime(cover.format()))) {
          return;
        }
      }
      return;
    }
    return;
  }

  const List<VariantMap> pictures = ref.complexProperties("PICTURE");
  for (const auto& picture : pictures) {
    const ByteVector data = picture.value("data").value<ByteVector>();
    const std::string mime =
        sanitize_utf8(picture.value("mimeType").value<String>().to8Bit(true));
    const uint8_t* ptr =
        data.isEmpty() ? nullptr
                       : reinterpret_cast<const uint8_t*>(data.data());
    if (!visitor(userdata, ptr, data.size(), mime.c_str())) {
      return;
    }
  }
}

int bits_per_sample(const AudioProperties* audio) {
  if (const auto* properties = dynamic_cast<const FLAC::Properties*>(audio)) {
    return properties->bitsPerSample();
  }
  if (const auto* properties = dynamic_cast<const MP4::Properties*>(audio)) {
    return properties->bitsPerSample();
  }
  if (const auto* properties =
          dynamic_cast<const RIFF::WAV::Properties*>(audio)) {
    return properties->bitsPerSample();
  }
  if (const auto* properties =
          dynamic_cast<const RIFF::AIFF::Properties*>(audio)) {
    return properties->bitsPerSample();
  }
  if (const auto* properties = dynamic_cast<const APE::Properties*>(audio)) {
    return properties->bitsPerSample();
  }
  if (const auto* properties =
          dynamic_cast<const WavPack::Properties*>(audio)) {
    return properties->bitsPerSample();
  }
  if (const auto* properties = dynamic_cast<const ASF::Properties*>(audio)) {
    return properties->bitsPerSample();
  }
  if (const auto* properties = dynamic_cast<const DSF::Properties*>(audio)) {
    return properties->bitsPerSample();
  }
  if (const auto* properties = dynamic_cast<const DSDIFF::Properties*>(audio)) {
    return properties->bitsPerSample();
  }
  if (const auto* properties =
          dynamic_cast<const TrueAudio::Properties*>(audio)) {
    return properties->bitsPerSample();
  }
  if (const auto* properties =
          dynamic_cast<const Shorten::Properties*>(audio)) {
    return properties->bitsPerSample();
  }
  return 0;
}

void format_names(const File* file, const AudioProperties* audio,
                  std::string& codec, std::string& container) {
  codec = "unknown";
  container = "unknown";

  if (dynamic_cast<const MPEG::File*>(file)) {
    const auto* properties = dynamic_cast<const MPEG::Properties*>(audio);
    if (properties && properties->isADTS()) {
      codec = "aac";
      container = "aac";
    } else {
      codec = "mp3";
      container = "mp3";
    }
  } else if (dynamic_cast<const FLAC::File*>(file)) {
    codec = "flac";
    container = "flac";
  } else if (dynamic_cast<const MP4::File*>(file)) {
    container = "mp4";
    codec = "unknown";
    if (const auto* properties = dynamic_cast<const MP4::Properties*>(audio)) {
      switch (properties->codec()) {
        case MP4::Properties::AAC:
          codec = "aac";
          break;
        case MP4::Properties::ALAC:
          codec = "alac";
          break;
        case MP4::Properties::FLAC:
          codec = "flac";
          break;
        case MP4::Properties::Opus:
          codec = "opus";
          break;
        case MP4::Properties::Unknown:
        default:
          break;
      }
    }
  } else if (dynamic_cast<const Ogg::Vorbis::File*>(file)) {
    codec = "vorbis";
    container = "ogg";
  } else if (dynamic_cast<const Ogg::Opus::File*>(file)) {
    codec = "opus";
    container = "ogg";
  } else if (dynamic_cast<const RIFF::WAV::File*>(file)) {
    codec = "pcm";
    container = "wav";
  } else if (dynamic_cast<const RIFF::AIFF::File*>(file)) {
    codec = "aiff";
    container = "aiff";
  } else if (dynamic_cast<const APE::File*>(file)) {
    codec = "ape";
    container = "ape";
  } else if (dynamic_cast<const WavPack::File*>(file)) {
    codec = "wavpack";
    container = "wavpack";
  } else if (dynamic_cast<const ASF::File*>(file)) {
    codec = "wma";
    container = "asf";
  } else if (dynamic_cast<const MPC::File*>(file)) {
    codec = "mpc";
    container = "mpc";
  } else if (dynamic_cast<const DSF::File*>(file)) {
    codec = "dsf";
    container = "dsf";
  } else if (dynamic_cast<const DSDIFF::File*>(file)) {
    codec = "dsdiff";
    container = "dsdiff";
  } else if (dynamic_cast<const TrueAudio::File*>(file)) {
    codec = "tta";
    container = "tta";
  } else if (dynamic_cast<const Shorten::File*>(file)) {
    codec = "shorten";
    container = "shorten";
  }
}

void free_property(mm_taglib_owned_property& property) noexcept {
  std::free(property.key);
  if (property.values) {
    for (size_t i = 0; i < property.value_count; i++) {
      std::free(property.values[i]);
    }
  }
  std::free(property.values);
  property = {};
}

struct MetadataOwner {
  mm_taglib_metadata* value;
  ~MetadataOwner() { mm_taglib_metadata_free(value); }
  mm_taglib_metadata* release() noexcept {
    mm_taglib_metadata* out = value;
    value = nullptr;
    return out;
  }
};

struct StringsOwner {
  mm_taglib_strings value{};
  ~StringsOwner() { mm_taglib_strings_free(&value); }
};

mm_taglib_metadata* read_from_handle(const mm_taglib_file& file,
                                     int picture_mode,
                                     mm_taglib_picture_visitor visitor,
                                     void* userdata, int* status,
                                     char** message) {
  MetadataOwner metadata{static_cast<mm_taglib_metadata*>(
      std::calloc(1, sizeof(mm_taglib_metadata)))};
  if (!metadata.value) {
    throw std::bad_alloc();
  }

  const File* raw = file.ref.file();
  if (!raw) {
    set_error(MM_TAGLIB_INTERNAL, "file handle is not open", status, message);
    return nullptr;
  }
  const AudioProperties* audio = file.ref.audioProperties();
  if (audio) {
    metadata.value->length_ms = audio->lengthInMilliseconds();
    metadata.value->bitrate = audio->bitrate();
    metadata.value->sample_rate = audio->sampleRate();
    metadata.value->channels = audio->channels();
    metadata.value->bits_per_sample = bits_per_sample(audio);
  }
  std::string codec;
  std::string container;
  format_names(raw, audio, codec, container);
  metadata.value->codec = duplicate(codec);
  metadata.value->container = duplicate(container);
  fill_properties(metadata.value, file.ref.properties());
  if (picture_mode == MM_TAGLIB_PICTURES_FULL) {
    fill_pictures(metadata.value, file.ref.complexProperties("PICTURE"));
  } else if (picture_mode == MM_TAGLIB_PICTURES_INSPECT) {
    inspect_pictures(file.ref, visitor, userdata);
  }
  return metadata.release();
}

int save_impl(mm_taglib_file* file, int id3v2_version, char** message) {
  if (id3v2_version != 3 && id3v2_version != 4) {
    set_error(MM_TAGLIB_INVALID_INPUT, "ID3v2 version must be 3 or 4", nullptr,
              message);
    return MM_TAGLIB_INVALID_INPUT;
  }
  const ID3v2::Version version =
      id3v2_version == 3 ? ID3v2::v3 : ID3v2::v4;
  File* raw = file->ref.file();
  if (!raw) {
    set_error(MM_TAGLIB_INTERNAL, "file handle is not open", nullptr, message);
    return MM_TAGLIB_INTERNAL;
  }

  bool saved = false;
  if (auto* mpeg = dynamic_cast<MPEG::File*>(raw)) {
    saved = mpeg->save(MPEG::File::AllTags, File::StripNone, version);
  } else if (auto* wav = dynamic_cast<RIFF::WAV::File*>(raw)) {
    saved = wav->save(RIFF::WAV::File::AllTags, File::StripNone, version);
  } else if (auto* aiff = dynamic_cast<RIFF::AIFF::File*>(raw)) {
    saved = aiff->save(version);
  } else if (auto* dsf = dynamic_cast<DSF::File*>(raw)) {
    saved = dsf->save(version);
  } else if (auto* dsdiff = dynamic_cast<DSDIFF::File*>(raw)) {
    saved = dsdiff->save(DSDIFF::File::AllTags, File::StripNone, version);
  } else {
    saved = file->ref.save();
  }
  if (!saved) {
    set_error(MM_TAGLIB_SAVE, "TagLib failed to save the file", nullptr,
              message);
    return MM_TAGLIB_SAVE;
  }
  return MM_TAGLIB_OK;
}

template <typename Lock, typename Result, typename Body>
Result guarded_with_lock(int* status, char** message, Result failure,
                         Body body) noexcept {
  ensure_taglib_initialized();
  const Lock lock(taglib_rw_mutex());
  clear_outputs(status, message);
  try {
    return body();
  } catch (const std::bad_alloc&) {
    set_error(MM_TAGLIB_INTERNAL, "out of memory", status, message);
  } catch (const std::exception& error) {
    set_error(MM_TAGLIB_INTERNAL, error.what(), status, message);
  } catch (...) {
    set_error(MM_TAGLIB_INTERNAL, "unknown C++ exception", status, message);
  }
  return failure;
}

template <typename Result, typename Body>
Result guarded_read(int* status, char** message, Result failure,
                    Body body) noexcept {
  return guarded_with_lock<std::shared_lock<std::shared_mutex>>(
      status, message, failure, std::move(body));
}

template <typename Result, typename Body>
Result guarded_write(int* status, char** message, Result failure,
                     Body body) noexcept {
  return guarded_with_lock<std::unique_lock<std::shared_mutex>>(
      status, message, failure, std::move(body));
}

mm_taglib_metadata* read_path_impl(const FileName& name, int picture_mode,
                                   mm_taglib_picture_visitor visitor,
                                   void* userdata, int* status,
                                   char** message) {
  if (picture_mode != MM_TAGLIB_PICTURES_NONE &&
      picture_mode != MM_TAGLIB_PICTURES_INSPECT &&
      picture_mode != MM_TAGLIB_PICTURES_FULL) {
    set_error(MM_TAGLIB_INVALID_INPUT, "invalid picture mode", status, message);
    return nullptr;
  }
  auto file = open_stream_impl(name, false, AudioProperties::Average, status,
                               message);
  if (!file) {
    return nullptr;
  }
  return read_from_handle(*file, picture_mode, visitor, userdata, status,
                          message);
}

}  // namespace

extern "C" {
mm_taglib_file* mm_taglib_open(const char* path, int* status, char** message) {
  return guarded_write(
      status, message, static_cast<mm_taglib_file*>(nullptr),
      [&]() -> mm_taglib_file* {
        if (!path) {
          set_error(MM_TAGLIB_INVALID_INPUT, "path is null", status, message);
          return nullptr;
        }
        auto file = open_stream_impl(FileName(path), true,
                                     AudioProperties::Average, status, message);
        return file.release();
      });
}

#ifdef _WIN32
mm_taglib_file* mm_taglib_open_utf16(const wchar_t* path, int* status,
                                     char** message) {
  return guarded_write(
      status, message, static_cast<mm_taglib_file*>(nullptr),
      [&]() -> mm_taglib_file* {
        if (!path) {
          set_error(MM_TAGLIB_INVALID_INPUT, "path is null", status, message);
          return nullptr;
        }
        auto file = open_stream_impl(FileName(path), true,
                                     AudioProperties::Average, status, message);
        return file.release();
      });
}
#endif

void mm_taglib_file_free(mm_taglib_file* file) {
  if (!file) {
    return;
  }
  ensure_taglib_initialized();
  if (file->writable) {
    const std::unique_lock<std::shared_mutex> lock(taglib_rw_mutex());
    delete file;
  } else {
    const std::shared_lock<std::shared_mutex> lock(taglib_rw_mutex());
    delete file;
  }
}

mm_taglib_metadata* mm_taglib_read(const mm_taglib_file* file, int* status,
                                   char** message) {
  return guarded_read(
      status, message, static_cast<mm_taglib_metadata*>(nullptr),
      [&]() -> mm_taglib_metadata* {
        if (!file) {
          set_error(MM_TAGLIB_INVALID_INPUT, "file handle is null", status,
                    message);
          return nullptr;
        }
        return read_from_handle(*file, MM_TAGLIB_PICTURES_FULL, nullptr,
                                nullptr, status, message);
      });
}

mm_taglib_metadata* mm_taglib_read_path(const char* path, int picture_mode,
                                        mm_taglib_picture_visitor visitor,
                                        void* userdata, int* status,
                                        char** message) {
  return guarded_read(
      status, message, static_cast<mm_taglib_metadata*>(nullptr),
      [&]() -> mm_taglib_metadata* {
        if (!path) {
          set_error(MM_TAGLIB_INVALID_INPUT, "path is null", status, message);
          return nullptr;
        }
        return read_path_impl(FileName(path), picture_mode, visitor, userdata,
                              status, message);
      });
}

#ifdef _WIN32
mm_taglib_metadata* mm_taglib_read_path_utf16(const wchar_t* path,
                                              int picture_mode,
                                              mm_taglib_picture_visitor visitor,
                                              void* userdata, int* status,
                                              char** message) {
  return guarded_read(
      status, message, static_cast<mm_taglib_metadata*>(nullptr),
      [&]() -> mm_taglib_metadata* {
        if (!path) {
          set_error(MM_TAGLIB_INVALID_INPUT, "path is null", status, message);
          return nullptr;
        }
        return read_path_impl(FileName(path), picture_mode, visitor, userdata,
                              status, message);
      });
}
#endif

void mm_taglib_metadata_free(mm_taglib_metadata* metadata) {
  if (!metadata) {
    return;
  }
  if (metadata->properties) {
    for (size_t i = 0; i < metadata->property_count; i++) {
      free_property(metadata->properties[i]);
    }
  }
  std::free(metadata->properties);
  if (metadata->pictures) {
    for (size_t i = 0; i < metadata->picture_count; i++) {
      mm_taglib_picture& picture = metadata->pictures[i];
      std::free(const_cast<uint8_t*>(picture.data));
      std::free(const_cast<char*>(picture.mime_type));
      std::free(const_cast<char*>(picture.description));
      std::free(const_cast<char*>(picture.picture_type));
    }
  }
  std::free(metadata->pictures);
  std::free(const_cast<char*>(metadata->codec));
  std::free(const_cast<char*>(metadata->container));
  std::free(metadata);
}

int mm_taglib_set_properties(mm_taglib_file* file,
                             const mm_taglib_property* properties,
                             size_t property_count,
                             mm_taglib_strings* unsaved, char** message) {
  if (unsaved) {
    unsaved->items = nullptr;
    unsaved->count = 0;
  }
  return guarded_write<int>(nullptr, message, MM_TAGLIB_INTERNAL, [&]() -> int {
    if (!file || (!properties && property_count > 0) || !unsaved) {
      set_error(MM_TAGLIB_INVALID_INPUT, "invalid argument", nullptr, message);
      return MM_TAGLIB_INVALID_INPUT;
    }
    PropertyMap map;
    // TagLib's PropertyMap cannot hold an empty value list, and replacing the
    // whole map removes a key that is absent from it. Those keys are reported
    // as unsaved so the caller learns the requested values were not stored.
    std::vector<String> empty_keys;
    for (size_t i = 0; i < property_count; i++) {
      const mm_taglib_property& source = properties[i];
      if (!source.key || (!source.values && source.value_count > 0)) {
        set_error(MM_TAGLIB_INVALID_INPUT, "invalid property", nullptr, message);
        return MM_TAGLIB_INVALID_INPUT;
      }
      StringList values;
      for (size_t j = 0; j < source.value_count; j++) {
        if (!source.values[j]) {
          set_error(MM_TAGLIB_INVALID_INPUT, "invalid property value", nullptr,
                    message);
          return MM_TAGLIB_INVALID_INPUT;
        }
        values.append(utf8_to_taglib_string(source.values[j]));
      }
      const String key = utf8_to_taglib_string(source.key);
      if (values.isEmpty()) {
        empty_keys.push_back(key);
        continue;
      }
      map.insert(key, values);
    }

    const PropertyMap ignored = file->ref.setProperties(map);
    const size_t count = ignored.size() + empty_keys.size();
    if (count > 0) {
      StringsOwner out;
      out.value.items = static_cast<char**>(std::calloc(count, sizeof(char*)));
      if (!out.value.items) {
        throw std::bad_alloc();
      }
      out.value.count = count;
      size_t index = 0;
      for (const auto& [key, values] : ignored) {
        out.value.items[index++] = duplicate(key);
      }
      for (const String& key : empty_keys) {
        out.value.items[index++] = duplicate(key);
      }
      *unsaved = out.value;
      out.value = {};
    }
    return MM_TAGLIB_OK;
  });
}

int mm_taglib_set_pictures(mm_taglib_file* file,
                           const mm_taglib_picture* pictures,
                           size_t picture_count, char** message) {
  return guarded_write<int>(nullptr, message, MM_TAGLIB_INTERNAL, [&]() -> int {
    if (!file || (!pictures && picture_count > 0)) {
      set_error(MM_TAGLIB_INVALID_INPUT, "invalid argument", nullptr, message);
      return MM_TAGLIB_INVALID_INPUT;
    }
    List<VariantMap> list;
    for (size_t i = 0; i < picture_count; i++) {
      const mm_taglib_picture& source = pictures[i];
      if (!source.data && source.data_len > 0) {
        set_error(MM_TAGLIB_INVALID_INPUT, "picture data is null", nullptr,
                  message);
        return MM_TAGLIB_INVALID_INPUT;
      }
      if (source.data_len > std::numeric_limits<unsigned int>::max()) {
        set_error(MM_TAGLIB_INVALID_INPUT, "picture is too large", nullptr,
                  message);
        return MM_TAGLIB_INVALID_INPUT;
      }
      VariantMap map;
      map.insert("data", ByteVector(reinterpret_cast<const char*>(source.data),
                                    static_cast<unsigned int>(source.data_len)));
      map.insert("mimeType", utf8_to_taglib_string(source.mime_type));
      map.insert("description", utf8_to_taglib_string(source.description));
      map.insert("pictureType", utf8_to_taglib_string(source.picture_type));
      list.append(map);
    }
    if (!file->ref.setComplexProperties("PICTURE", list)) {
      set_error(MM_TAGLIB_UNSUPPORTED,
                "the file format does not store pictures", nullptr, message);
      return MM_TAGLIB_UNSUPPORTED;
    }
    return MM_TAGLIB_OK;
  });
}

int mm_taglib_save(mm_taglib_file* file, int id3v2_version, char** message) {
  return guarded_write<int>(nullptr, message, MM_TAGLIB_INTERNAL, [&]() -> int {
    if (!file) {
      set_error(MM_TAGLIB_INVALID_INPUT, "file handle is null", nullptr,
                message);
      return MM_TAGLIB_INVALID_INPUT;
    }
    return save_impl(file, id3v2_version, message);
  });
}

void mm_taglib_strings_free(mm_taglib_strings* strings) {
  if (!strings) {
    return;
  }
  if (strings->items) {
    for (size_t i = 0; i < strings->count; i++) {
      std::free(strings->items[i]);
    }
  }
  std::free(strings->items);
  strings->items = nullptr;
  strings->count = 0;
}

void mm_taglib_message_free(char* message) { std::free(message); }

#define MM_TAGLIB_STR_INNER(value) #value
#define MM_TAGLIB_STR(value) MM_TAGLIB_STR_INNER(value)

const char* mm_taglib_version(void) {
  return MM_TAGLIB_STR(TAGLIB_MAJOR_VERSION) "." MM_TAGLIB_STR(
      TAGLIB_MINOR_VERSION) "." MM_TAGLIB_STR(TAGLIB_PATCH_VERSION);
}

}  // extern "C"

# Music Manage 桌面版

Music Manage 用于管理本地音乐库：浏览曲目、专辑和艺术家，编辑标签与封面，播放和转码音频。桌面版使用 Tauri、Rust 和 React；[根目录 README](../README.md) 描述的是旧版 Go Web 服务，不是桌面版的启动说明。

## 预览界面

在仓库根目录使用 Node.js 26 和 npm：

```bash
npm ci
```

```bash
npm run dev
```

打开 Vite 输出的本地地址。浏览器开发模式使用示例数据，不会读写真实音乐库；生产前端需要在桌面外壳中运行。

## 运行桌面版

需要 Rust（见 [rust-toolchain.toml](../rust-toolchain.toml)）、CMake、系统 C++ 工具链和与本机架构匹配的 `ffmpeg` / `ffprobe`。检出源码时一并取得 TagLib 及其嵌套子模块：

```bash
git submodule update --init --recursive
```

macOS 只支持 Apple Silicon（arm64），不提供 Intel Mac 或 Universal 版本。请在原生 arm64 终端中，于仓库根目录依次执行下面两步。升级已有工作区时也要跑第一步：它判断是否需要重建 LAME，并检查最终工具是否去除了内嵌解码器。第二步的 SHA-256 校验只保证复制的是清单所列文件，不能把旧版工具升级成新版。

```bash
scripts/build-ffmpeg/build.sh aarch64-apple-darwin
```

```bash
scripts/prepare-sidecars.sh aarch64-apple-darwin
```

保持上面的 Vite 开发服务器运行在 `localhost:5173`，在另一终端的仓库根目录启动桌面外壳：

```bash
npm run tauri -- dev
```

其他目标的工具链、Sidecar 和打包步骤见[构建与分发说明](ci.md)。桌面模式会访问本地音乐文件；第一次尝试标签编辑或转码时，可先选一个测试目录。

## 权利与第三方组件

项目对自己有权处分的原创部分采用 [CC0 1.0 公有领域贡献声明](../PUBLIC-DOMAIN.md)：在法律允许的范围内放弃著作权及相关权利；不能放弃时适用 [CC0 全文](../CC0-1.0.txt)中的后备授权。这不改变第三方代码或素材原有的权利。

在 **设置 → 关于** 中可离线阅读自有作品声明，以及 TagLib、FFmpeg、LAME 和 libopus 的许可文本。分发衍生安装包时，不要移除第三方声明；音频工具的固定源码版本和构建方法见[对应源码说明](../scripts/build-ffmpeg/LICENSES/SOURCE_OFFER.md)。

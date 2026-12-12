# OmniDesk

纯 Rust 构建的极简纯黑、全插件化、AI 原生跨平台（Linux / macOS / Windows）多屏远程桌面微内核引擎 · 在线体验与架构主页：https://soul667.github.io/omnidesk/

<details>
<summary>🚀 一键编译与启动指南</summary>

> [!TIP]
> 生产部署与压测请务必开启 `--release`（已配置 Thin-LTO 与 `AVX2` / `NEON` 硬件矢量化加速）；Linux 编译仅需安装 `libxcb1-dev` 头文件。

| 运行模式 | 命令 | 说明 |
| :--- | :--- | :--- |
| 远程桌面服务 | `cargo run --release -- serve --bind 0.0.0.0:9870 --fps 60 --plugin-dir ./plugins` | 启动多屏 Web 端与 HTTP MCP |
| 门禁与口令管理 | `cargo run --release -- auth` | 查看当前 2FA 二维码密钥与信任 IP |
| 实机性能基准 | `cargo run --release -- bench --iterations 40` | 多屏抓帧、SIMD 与编解码跑分 |
| 标准 MCP 服务 | `cargo run --release -- mcp --plugin-dir ./plugins` | 大模型 Agent `stdio` 具身接入 |

> <details>
> <summary>├─ 陌生 IP 首次「密码 + 2FA」登录自动永久加白</summary>
>
> 首次启动自动生成本机私密 `omnidesk_security.json`（已被 `.gitignore` 严格排除，初始默认密码 `omnidesk2026`）。陌生设备 IP 首次打开网页时输入密码与 6 位 RFC 6238 动态验证码，校验通过后该 IP 自动写入信任设备清单，后续同 IP 访问直接免输秒进。
>
> </details>
>
> <details>
> <summary>└─ 极简纯黑 UI 与右侧自选贴边悬浮栏</summary>
>
> 界面坚持零彩色干扰纯黑白灰阶与 `9px / 6px` 同心圆角几何：顶栏仅专注多屏毫秒级切换与帧率；右侧贴边悬浮组件默认集成「中英输入、物理黑屏防窥、显示桌面、桌面触发概览、双向剪贴板、无损截屏」，点击底部 `+` 或插件面板「+悬浮」即可自由增删与上下拖拽排序。
>
> </details>

</details>

<details>
<summary>⚡ 六大 Crate 微内核架构与性能特性</summary>

| Crate 模块 | 核心职责 | 关键技术 |
| :--- | :--- | :--- |
| `omnidesk-core` | 帧缓冲池、SIMD 扫描与安全门禁 | 64B 对齐帧池 + AVX2/NEON + TOTP |
| `omnidesk-platform` | Linux / macOS / Windows 跨端层 | MIT-SHM/RandR + CoreGraphics + Win32 |
| `omnidesk-codecs` | 内容感知无损/弱网自适应编解码 | 3B 纯色块 + 4:4:4 QOI + 整包 LZ4 |
| `omnidesk-wasm` | 免重编外部 `.wat` / `.wasm` 沙箱 | `wasmi` 微秒级像素打码与焦点增强 |
| `omnidesk-ai` | 零拷贝共享帧环、MCP 与视觉代操 | `/dev/shm` Seqlock + 7 工具 MCP + VLM |
| `omnidesk-daemon` | 按需休眠调度器与极简 Web 工作台 | `0%` 闲置休眠 + `15Hz` 静默省电 + Axum |

> <details>
> <summary>├─ 四屏 2560×1440（14.75 MP）实测表现</summary>
>
> 每块物理屏拥有独立 MIT-SHM 共享内存通道与动态 RandR 根窗口自愈能力；无人观看的副屏进入真休眠并自动收缩帧池内存（`0.00%` CPU），静止阅读超过 `2.2s` 自动切入 `15Hz` 静默降频，任意键鼠输入在 `<1ms` 内瞬时恢复 `60/120Hz` 满帧，2% 脏块增量编码仅需 `0.11 ms`。
>
> </details>
>
> <details>
> <summary>└─ 21 项热插拔实用插件开箱即用</summary>
>
> 内置「物理防窥黑屏（硬件 LUT 压黑物理显示器而远程画面保持 100% 正常亮度，断连自动恢复）、拖拽传文件直达系统下载目录并自动复制路径、防休眠保活、跨端中英输入法秒切、系统组合键直发、原画 4:4:4 无损 PNG 截屏、中心代码无损增强、右上角通知弹窗打码」等 21 项插件，全部支持运行时热开关与微秒级耗时探针。
>
> </details>

</details>

<details>
<summary>🤖 外部 Python / C++ AI 进程零拷贝读帧与 GitHub Pages</summary>

| 集成入口 | 路径 | 用途 |
| :--- | :--- | :--- |
| Python 零拷贝示例 | `examples/shm_zero_copy_ai_reader.py` | `mmap` 无锁读取 BGRA 原始帧 |
| 自定义 WASM 插件 | `plugins/*.wat` | 放入目录启动自动热加载（`opt_` 前缀默认关闭） |
| GitHub Pages 官网 | `docs/index.html` | 推送 `main` 分支由 GitHub Actions 自动部署 |

> <details>
> <summary>└─ 运行零拷贝共享内存读帧示例</summary>
>
> 在服务端运行期间执行 `python3 examples/shm_zero_copy_ai_reader.py 0`，即可在数微秒内通过 `/dev/shm/omnidesk_mon_0.shm` 的 64 字节 Seqlock 头无锁读取 `2560×1440` 原始桌面像素，零网络序列化开销。
>
> </details>

</details>

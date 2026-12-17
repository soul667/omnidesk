# OmniDesk

纯 Rust 打造的极简纯黑、万物皆插件、原生为 AI Agent 而生的跨平台（Linux / macOS / Windows）多屏远程桌面微内核 · 在线动效主页：https://soul667.github.io/omnidesk/

## v0.2.0 使用要点

- 在 Linux X11 上，按 `Alt+W` 搜索、聚焦或移动窗口，按 `Alt+Shift+D` 进入应用栏。可以固定应用，或把窗口收拢到当前屏幕后再恢复。可选的 Linux 崩溃恢复助手需使用 `cargo build --release -p omnidesk-daemon --features dock-guardian` 构建，且原 X11 连接须仍然有效。
- `Tab` 在本地导航；选择「控制远端键盘」并按回车进入远端，`F8` 返回本地。重连后可查看未发送的输入。剪贴板支持手动传输和可选的自动同步。
- 从「截屏」选择区域，在浏览器中保存 PNG、GIF、支持的 MP4 或关键帧，详见[区域录制说明](docs/region-capture.md)。启用的遮罩也适用于新截图、缩略图和画面问答；请逐屏核对范围，已显示和录制的内容不会被追溯遮挡。
- 物理防窥会在最后一个观看连接断开时尝试恢复每块屏幕的原亮度。Linux 可将 `OMNIDESK_CURTAIN_RECOVERY_DIR` 设为本用户独占、权限 `0700` 的本地目录绝对路径，每个显示会话单独使用。异常退出后仅在能核对会话、屏幕身份和亮度时恢复。
- Linux 麦克风映射默认关闭，需要原生 PulseAudio、`pactl`、`module-pipe-source` 和同源 HTTPS/WSS。主机设置 `OMNIDESK_MIC_ORIGIN` 为完整来源（例如 `https://desk.example:8443`，不带路径），代理应保留 Host、Origin 和客户端身份或单独实施访问控制。在插件中允许映射后，还需用户点击「开始共享本机麦克风」并授权。远端应用选择 `OmniDesk_Microphone`；切屏、页面隐藏或断连都会停止共享。

<details>
<summary>📦 免编译一键安装（Linux .deb / .rpm / macOS / Windows 预编译包）</summary>

> [!TIP]
> GitHub Actions 已自动打包全平台预编译版本（内置全部 WASM 插件与 Linux `systemd` 用户自启服务），无需安装 Rust 工具链即可直接下载使用：https://github.com/soul667/omnidesk/releases/latest

| 系统平台 | 安装方式 / 安装包 | 启动命令 |
| :--- | :--- | :--- |
| Linux / macOS 一键脚本 | `curl -fsSL https://soul667.github.io/omnidesk/install.sh \| sh` | `omnidesk` |
| Ubuntu / Debian | `sudo apt install ./omnidesk_0.2.0_amd64.deb` | `omnidesk` 或 `systemctl --user enable --now omnidesk` |
| Fedora / RHEL | `sudo dnf install ./omnidesk-0.2.0-1.x86_64.rpm` | `omnidesk` |
| 通用 Linux 便携包 | 解压 `omnidesk-v0.2.0-x86_64-unknown-linux-gnu.tar.gz` | `./omnidesk` |
| macOS (Apple Silicon) | 解压 `omnidesk-v0.2.0-aarch64-apple-darwin.tar.gz` | `./omnidesk` |
| Windows (`x86_64`) | 解压 `omnidesk-v0.2.0-x86_64-pc-windows-msvc.zip` | 双击或执行 `omnidesk.exe` |

> <details>
> <summary>├─ 陌生 IP 首次「密码 + 2FA」登录自动永久加白</summary>
>
> 首次启动自动在 `~/.config/omnidesk/omnidesk_security.json`（源码目录运行时在当前目录，初始默认密码 `omnidesk2026`）生成安全门禁配置。可执行 `omnidesk auth` 查看当前 6 位 TOTP 验证码；陌生设备 IP 首次打开 `http://<主机IP>:9870` 验证通过后自动写入信任清单，后续免输秒进。
>
> </details>
>
> <details>
> <summary>└─ 极简纯黑 UI 与右侧贴边自选插件悬浮栏</summary>
>
> 界面采用零彩色干扰纯黑白灰阶与 `9px / 6px` 同心圆角几何：顶栏专注多屏毫秒级切换；右侧贴边悬浮组件默认钉选「中英输入、物理黑屏防窥、显示桌面、桌面触发概览、双向剪贴板、无损截屏」，点击底部 `+` 即可随时将任意高频插件钉入悬浮栏或拖拽排序。
>
> </details>

</details>

<details>
<summary>⚡ 核心设计理念：AI × 插件化微内核与六大 Crate 架构</summary>

| Crate 模块 | 核心职责 | 关键技术 |
| :--- | :--- | :--- |
| `omnidesk-core` | 帧缓冲池、SIMD 脏块与门禁 | 64B 对齐帧池 + AVX2/NEON + TOTP |
| `omnidesk-platform` | Linux / macOS / Windows 采集层 | MIT-SHM/RandR 自愈 + Quartz + Win32 |
| `omnidesk-codecs` | 内容感知 4:4:4 无损编解码 | 3B 纯色块快径 + L1 QOI + 整包 LZ4 |
| `omnidesk-wasm` | 免重编外部 `.wat` / `.wasm` 沙箱 | `wasmi` 微秒级弹窗脱敏与焦点增强 |
| `omnidesk-ai` | 零拷贝共享帧环、MCP 与视觉代操 | `/dev/shm` Seqlock + 7 工具 MCP + VLM |
| `omnidesk-daemon` | 按需休眠调度器与插件工作台 | `0%` 真休眠 + `15Hz` 静默省电 + Axum |

> <details>
> <summary>├─ 直击三大痛点：四屏 2560×1440（14.75 MP）实测表现</summary>
>
> 每块物理屏拥有独立 MIT-SHM 通道与 `0.25s` 动态 RandR 根几何自愈能力，彻底终结 DPMS 休眠唤醒 `1px` 黑线崩坏；无人观看副屏进入 `0.00%` 真休眠并自动收缩帧池内存，静止阅读 `2.2s` 切入 `15Hz` 省电模式，动键鼠 `<1ms` 瞬醒满帧，`2%` 脏块增量编码仅需 `0.11 ms`。
>
> </details>
>
> <details>
> <summary>└─ 内置热插拔插件与零拷贝 AI 帧环</summary>
>
> 物理防窥黑屏（硬件 LUT 压黑物理显示器而远程画面 100% 正常亮屏）、拖拽传文件直达下载目录、防休眠保活、跨端中英秒切、WASM 编码前弹窗打码全部解耦为独立微内核节点；外部 Python / RL / VLM 进程可通过 `python3 examples/shm_zero_copy_ai_reader.py 0` 在 `4.1 µs` 内零拷贝直读 `/dev/shm/omnidesk_mon_0.shm` 原始像素，或通过 `/mcp` 调度 `dx-mouse` 28Hz 视觉点击。
>
> </details>

</details>

<details>
<summary>🛠️ 从源码构建与压测（开发者模式）</summary>

| 运行模式 | 命令 | 说明 |
| :--- | :--- | :--- |
| 启动服务 | `cargo run --release -- serve --bind 0.0.0.0:9870 --fps 60` | 启动多屏 Web 端与 HTTP MCP |
| 口令与设备 | `cargo run --release -- auth` | 查看 2FA 密钥与信任设备 IP |
| 实机跑分 | `cargo run --release -- bench --iterations 40` | 多屏抓帧、SIMD 与编解码基准 |
| 本地打包 | `./scripts/package-linux.sh target/release/omnidesk 0.2.0 amd64 x86_64-unknown-linux-gnu dist` | 生成 `.deb` / `.rpm` / `.tar.gz` |

> <details>
> <summary>└─ Linux 源码编译头文件依赖</summary>
>
> 若需从源码编译，Ubuntu / Debian 仅需执行 `sudo apt install pkg-config libxcb1-dev libxcb-randr0-dev libxcb-shm0-dev libxcb-xtest0-dev` 即可开启 Thin-LTO 与 `AVX2` 硬件矢量化构建。
>
> </details>

</details>

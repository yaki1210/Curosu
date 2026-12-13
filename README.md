# Curosu

Windows 上的 osu! lazer 风格光标覆盖层。

Curosu 基于 [OsuCursirWin](https://github.com/xyc-233/OsuCursirWin)，使用 Rust 重写，复刻 osu! lazer 的光标动画、缩放、发光与旋转效果。release 包约 **3.5 MB**。

> 非 osu! 官方项目，与 osu! 或 ppy 无关。

## 演示

[![Curosu 演示](https://i2.hdslb.com/bfs/archive/46fb84a45c885bd5553250883b43ed04e3d07dd7.jpg)](https://www.bilibili.com/video/BV1Cvbr6hEvd)

点击上方封面在 B 站观看演示视频。

## 特性

- 自绘 osu! 风格光标覆盖层，隐藏 Windows 系统光标
- 按下时缩放并发光，拖动时跟随鼠标旋转
- 设置中可切换松手动画：osu!lazer 模式直接弹性回正，经典模式在拖动松手后先转 3 圈再回正
- “光标”分区的“晃动鼠标定位”默认关闭。开启后可在“定位效果”中选择光标放大、聚光灯、十字准星、鼠标拖尾或白色直箭头。快速左右或上下晃动鼠标即可触发，按住鼠标或前台应用全屏时不触发。
  - 白色直箭头带着惯性跟随光标转向，移动越快，箭杆拉得越长。停下后，箭杆回弹，箭头朝光标尖端轻点两下。
- 支持按程序设置动画光标，全屏时仍显示，或在自带光标的游戏中始终隐藏
- 20 枚本地隐藏成就，按每行 4 枚排列。3 枚使用 osu! 原版 2× 图标，1 枚改编自 Flashlight 奖章，其余 16 枚为 Curosu 原创图标。点击已解锁的奖章可重播动画
- 支持敲击音效、悬停音效、音量调节和窗口拉伸提示
- 设置窗口支持分区导航、搜索、单项还原和应用光标规则。首次解锁后，侧栏会显示“成就”
- 设置侧栏底部的“已使用时间”显示累计运行时长，例如 `41d 19h 38m`。窄窗口可在“系统”分区查看，也可直接搜索“已使用时间”。
- 托盘图标、点击穿透、置顶和多显示器 DPI 自适应
- 鼠标钩子失效时自动回退到位置轮询

<details>
<summary>查看 20 枚隐藏成就的解锁方法（含剧透）</summary>

| 奖章 | Curosu 中的解锁条件 |
| --- | --- |
| Where Am I? | 开启“晃动鼠标定位”，2 秒内左右或上下快速晃动鼠标 10 次。首次移动确定方向，之后每次反向移动至少 44 个逻辑像素计 1 次。任意定位效果均可。 |
| Rhythm Is Just a Click Away | 保持稳定节奏，连续点击鼠标 16 次。左右键都算。 |
| Perfect Orbit | 按住鼠标，保持半径稳定，绕按下点连续同向转 10 圈。两种动画模式都可以。 |
| Cyclone | 使用 osu!lazer 动画，按住鼠标，绕按下点连续同向转至少 3 圈，其中任意一整圈达到 477 RPM 即可。顺逆时针均可，小幅回摆只扣除角度。 |
| Hamster Wheel | 使用 osu!lazer 动画，一次按住并绕按下点转满 100 圈。 |
| Courier Catapult | 在设置的“成就”分区按住任意已解锁的奖章，快速向左甩出并松手。奖章会保留在收藏中。 |
| Infinity | 在 9 秒内连续画出 3 个横向八字（∞），无需按键。 |
| WYSI | 在设置主界面的搜索框中输入 `727`。 |
| Seven Days | 累计运行 168 小时（7 天）。 |
| Thirty Days | 累计运行 720 小时（30 天）。 |
| Century Club | 累计运行 2400 小时（100 天）。 |
| Around the Sun | 累计运行 8760 小时（365 天）。 |
| Gray Thaumaturgy | 按住鼠标，5 秒内一笔画出闭合的五芒星。顺逆时针均可。 |
| The Strongest | 在成就页绕当前显示的第 9 枚奖章画一圈。顺逆时针均可，无需按键。 |
| if FC | 按住鼠标，绕按下点转满 99 圈，在第 100 圈完成前松手。两种动画模式均可。 |
| B.B.K.K.B.K.K. | 在「成就」分区标题上，按 170 BPM 敲「左左右右左右右」，空一拍后再敲一遍。组内每两下间隔约 353 毫秒，第 7 下到第 8 下间隔约 706 毫秒。每按对一次就点亮一格，休止时保持 7 格，按错或超时后整排淡出。 |
| Deconstruction Star | 3 秒内按 2 → 1 → 4 → 3 的列顺序悬停同一排的奖章。每次停留至少 100 毫秒，快速经过其他奖章不影响判定。 |
| Illuminati:on | 5 秒内沿同样的三个顶点连续画三圈近似等边三角形，回到起点。边长至少 200 个逻辑像素，顺逆均可，全程保持同向，无需点击。 |
| Are You Afraid Of The Dark? | 至少获得两枚奖章后，在设置主搜索框输入 `+FL`。聚光灯跟随鼠标，每次连击都会缩小光圈，11 连击时半径缩至初始的一半。依次悬停在亮起的奖章上，每次停留 120 毫秒，达成 12 连击即可解锁。停错会断连，光圈恢复原大小。按 Esc 退出。 |
| There You Are! | 解锁其余 15 枚非时长成就后，在成就页按住第一枚 Where Am I? 奖章，快速向左甩出并松手。奖章复位后，小光标会从图标里溜到右下角。等它停下后点击即可，没有时限。 |

时长成就按“已使用时间”计算，每 24 小时计为一天。托盘运行和前台应用全屏期间都计时，系统睡眠或休眠期间暂停计时。更新后，会自动补齐已有运行时长达到的奖章。

旋转奖章会等松手回弹结束再展示。同一次操作解锁多枚奖章时，动画会依次播放，每枚约 4.5 秒。按下任意鼠标键可立即关闭动画、停止解锁音效并跳过本批剩余提示。点击仍会传给下方窗口，已解锁的奖章都可以在设置里重播。所有记录保存在本机，不影响 osu! 账号。

前台应用全屏时，即使为该应用设置了“全屏时仍显示”，达成的奖章也只在本地记录，不弹窗、不播放解锁音效。进入全屏会中止正在播放的奖章提示，返回桌面后不会补播，可在设置里手动重播。

</details>

## 下载与安装

从 [Releases](https://github.com/omoidesu/Curosu/releases/latest) 下载 `curosu-win-x64.zip` 并解压，双击 `install.bat`（弹出 UAC 时点"是"）。脚本会把 `curosu.exe` 安装到 `C:\Program Files\Curosu` 并用本机自签名证书签名，之后从该目录启动即可（可创建快捷方式）。

> **为什么要运行安装脚本？** 程序清单请求了 `uiAccess="true"`，让光标能覆盖开始菜单、通知中心等系统窗口。Windows 要求这类程序必须**已签名**且位于**安全目录**（如 Program Files），否则启动会报错"从服务器返回了一个参照"（错误 8235）。安装脚本会在本机生成仅本机信任的自签名证书并完成签名，无需购买代码签名证书；换电脑后需重新运行一次脚本。

程序首次启动会打开设置窗口；关闭设置窗口只会将程序隐藏到托盘，不会退出。托盘图标操作如下：

| 操作 | 行为 |
| --- | --- |
| 左键单击 | 打开或聚焦设置窗口 |
| 右键单击 | 打开设置、关闭光标或退出程序 |

按 `Ctrl+F` 可以搜索设置。缩小窗口后，左侧分区会收起为图标，悬停可查看名称。点击设置项右侧的还原箭头可恢复默认值。按 `Esc` 可以清空搜索、返回上一级或将窗口隐藏到托盘。

Curosu 仅支持 Windows。部分独占全屏程序可能不会显示覆盖层，建议使用无边框或窗口化模式。

## 从源码构建

需要 Windows 和 Rust stable 工具链：

```powershell
cargo build --release
```

构建产物位于：

```text
target/release/curosu.exe
```

GitHub Actions 会在推送到 `main` 时构建 artifact，并在推送 `v*` tag 时自动创建 Release。

## 配置

“已使用时间”从首次运行支持计时的版本开始累计，每 24 小时折算为 1 天。程序在托盘或全屏游戏期间运行也会计时，电脑睡眠、休眠或程序退出期间不计。时长以毫秒为单位保存在 `%APPDATA%\Curosu\usage-ms`，每分钟和正常退出时保存。

配置文件位于 `%APPDATA%\Curosu\settings.json`：

| 字段 | 含义 | 默认值 |
| --- | --- | --- |
| `cursor_width` | 光标宽度（16–64 px） | `30` |
| `animation_style` | 动画风格（`"lazer"` 或 `"classic"`） | `"lazer"` |
| `shake_to_locate` | 晃动鼠标定位 | `false` |
| `locator_effect` | 定位效果（`"magnify"` 放大、`"spotlight"` 聚光灯、`"crosshair"` 十字准星、`"trail"` 拖尾、`"arrow"` 白色直箭头） | `"magnify"` |
| `tap_sound_enabled` | 敲击音效 | `true` |
| `tap_sound_volume` | 敲击音量（0–1） | `1.0` |
| `hover_sound_enabled` | 悬停音效 | `true` |
| `hover_sound_volume` | 悬停音量（0–1） | `1.0` |
| `hover_sound_as_resize_prompt` | 窗口拉伸时播放悬停音效 | `false` |
| `auto_start` | 开机自启 | `false` |
| `fullscreen_overlay_exclusion_executables` | 设置窗口中选择的全屏例外程序 | 空 |
| `always_hide_overlay_executables` | 处于前台时始终隐藏动画光标的程序 | 空 |

### 应用光标规则

先打开游戏或程序。在 Curosu 设置的“系统”分区点击“管理应用”，选择正在运行的窗口和动画光标规则，再点击“添加规则”。如果找不到目标窗口，点击“刷新列表”。

- **始终隐藏** 适用于自带光标的游戏。例如给《英雄无敌 3》的 `Heroes3.exe` 添加该规则后，游戏在前台时，窗口模式和全屏模式都会隐藏 Curosu 动画光标。切换到其他程序后，按新前台程序的规则显示。
- **全屏时仍显示** 沿用原来的“全屏例外”，让播放器等程序进入全屏时继续显示动画光标。已有的全屏例外会自动保留。

规则按程序文件名生效，同名程序的所有窗口共用一条规则。可以直接在列表中切换规则，或点击“移除”恢复默认行为。

> ### UAC 提示与光标显示
>
> 当 Curosu 启动等操作触发 UAC 提示时，Windows 默认会将 UAC 界面切换到 **Secure Desktop（安全桌面）**。由于光标覆盖层运行在普通用户桌面上，切换到 Secure Desktop 后，普通桌面上的光标将不可见。
>
> 如果需要在 UAC 提示显示期间仍保持光标可见，可以关闭 Secure Desktop。关闭后，UAC 提示会直接显示在当前用户的普通桌面上，与 Curosu 的覆盖层处于同一个 Desktop，因此不会因切换到 Secure Desktop 而使光标消失。
>
> **注意**：关闭 Secure Desktop 会降低 UAC 对桌面隔离和 UI 欺骗攻击的防护能力。建议仅在确有需要时启用。
>
> #### 方法一：管理员 CMD
>
> 关闭 Secure Desktop：
>
> ```bat
> reg add "HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System" /v PromptOnSecureDesktop /t REG_DWORD /d 0 /f
> ```
>
> 恢复 Windows 默认设置：
>
> ```bat
> reg add "HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System" /v PromptOnSecureDesktop /t REG_DWORD /d 1 /f
> ```
>
> #### 方法二：注册表编辑器
>
> 按 `Win + R`，输入 `regedit`，打开注册表编辑器。
>
> 定位到：
>
> ```text
> HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System
> ```
>
> 找到 `PromptOnSecureDesktop`：
>
> ```text
> 0  → 关闭 Secure Desktop，UAC 显示在普通用户桌面上
> 1  → 启用 Secure Desktop，恢复 Windows 默认行为
> ```
>
> 如果不存在 `PromptOnSecureDesktop`，在 `System` 下新建 `DWORD (32-bit) Value`，名称设置为 `PromptOnSecureDesktop`，然后将值设置为 `0`。
>
> 修改完成后，必要时重新登录 Windows 使设置生效。

## 技术实现

- Rust + Win32 API 实现透明分层窗口与全局光标覆盖
- 通过 `WH_MOUSE_LL` 捕获鼠标按下、移动和释放事件
- 使用 PNG 纹理进行双线性缩放、旋转和高光合成
- 使用 `eframe/egui` 实现设置窗口
- 使用 `UpdateLayeredWindow` 呈现预乘 ARGB 帧

## 许可

[MIT License](LICENSE)

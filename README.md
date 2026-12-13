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
- 点击可显示波纹、粒子或两者组合。常驻拖尾、转盘和节日彩蛋都有独立开关
- 支持打字时隐藏光标和低功耗模式
- 支持按前台程序单独设置大小、透明度、动效和音效，保留原有全屏例外和始终隐藏规则
- 支持敲击音效、悬停音效、音量调节和窗口拉伸提示
- 设置窗口支持分区导航、搜索、单项还原和个人统计
- 设置侧栏底部的“已使用时间”显示累计运行时长，例如 `41d 19h 38m`。窄窗口可在“系统”分区查看，也可直接搜索“已使用时间”。
- 托盘图标、点击穿透、置顶和多显示器 DPI 自适应
- 鼠标钩子失效时自动回退到位置轮询

## 下载与安装

从 [Releases](https://github.com/yaki1210/CurOsu/releases/latest) 下载 `curosu-win-x64.zip` 并解压，双击 `install.bat`（弹出 UAC 时点"是"）。脚本会把 `curosu.exe` 安装到 `C:\Program Files\Curosu` 并用本机自签名证书签名，之后从该目录启动即可（可创建快捷方式）。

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

### 光标效果与低功耗模式

以下选项默认关闭。前台应用全屏时，即使允许显示 Curosu 光标，也会暂停新特效、打字隐藏和鼠标统计。

- 在“光标”里选择**点击效果**，波纹在按下位置扩散，粒子向四周散开。
- 开启**常驻拖尾**后，可调整**拖尾长度**（40–500 px）和**拖尾粗细**（4–32 px）。两项均按屏幕 DPI 缩放。长度决定轨迹的最大长度，越长消退越慢。关闭后保留调整值。晃动定位期间会暂时收起常驻拖尾，定位用的“鼠标拖尾”效果不受这两个滑块影响。
- 开启**转盘效果**后，按住鼠标绕按下点转满一圈，圆心就会显示圈数和转速。每逢十圈显示金色 `BONUS!`，松开后淡出。顺时针、逆时针均可。
- **节日与日期彩蛋**可单独开启。按本机日期，元旦点击出现烟花，2 月 14 日出现爱心，7 月 27 日出现 `727`，10 月 31 日出现南瓜，12 月 24 日和 25 日出现雪花。
- **打字时隐藏光标**依据文字按键的按下状态判断。移动、点击或滚动鼠标可恢复显示。拖动鼠标或使用 Ctrl、Alt、Win 组合键时不会触发。Curosu 不安装键盘钩子，也不记录输入内容。
- “系统”里的**低功耗模式**会暂停每 4 毫秒一次的光标位置跟随，将动画刷新间隔从 10 毫秒调至 16 毫秒，释放高精度计时请求，减少粒子和拖尾采样点，并限制同时播放的特效数量。光标仍会随动画帧更新位置，实际帧率取决于 Windows 调度。

### 个人统计

点击设置侧栏底部的图表图标或已使用时间打开“个人统计”，也可以搜索“统计”。页面显示累计点击、估算移动距离、转圈数、单圈最高转速、近 7 天趋势和点击热力图。点击、距离、转圈三项可切换，悬停可查看数值。

“记录鼠标统计”默认开启，关闭后暂停新增统计并保留历史记录。数据从支持统计的版本开始累计。只在本机的 `%APPDATA%\Curosu\stats.json` 保存汇总值，热力图将整个虚拟桌面划成 16 × 9 格。文件不保存鼠标轨迹、单次点击坐标或应用名称。移动距离按屏幕物理像素估算，忽略长时间中断和单帧超过 1024 像素的跳变。

关闭鼠标统计后，已使用时间仍会累计。从首次运行支持计时的版本开始累计，每 24 小时折算为 1 天。程序在托盘或全屏游戏期间运行也会计时，电脑睡眠、休眠或程序退出期间不计。时长以毫秒为单位保存在 `%APPDATA%\Curosu\usage-ms`，每分钟和正常退出时保存。

### 设置字段

配置文件位于 `%APPDATA%\Curosu\settings.json`：

| 字段 | 含义 | 默认值 |
| --- | --- | --- |
| `cursor_width` | 光标宽度（16–64 px） | `30` |
| `cursor_opacity` | 光标不透明度（0.4–1） | `1.0` |
| `animation_style` | 动画风格（`"lazer"` 或 `"classic"`） | `"lazer"` |
| `shake_to_locate` | 晃动鼠标定位 | `false` |
| `locator_effect` | 定位效果（`"magnify"` 放大、`"spotlight"` 聚光灯、`"crosshair"` 十字准星、`"trail"` 拖尾、`"arrow"` 白色直箭头） | `"magnify"` |
| `click_effect` | 点击效果（`"off"`、`"ripple"`、`"particles"`、`"both"`） | `"off"` |
| `cursor_trail` | 常驻拖尾 | `false` |
| `trail_length` | 常驻拖尾最大长度（40–500 px） | `180` |
| `trail_width` | 常驻拖尾最宽处的粗细（4–32 px，含边缘光晕） | `14` |
| `spinner` | 转盘效果 | `false` |
| `seasonal` | 节日与日期彩蛋 | `false` |
| `hide_while_typing` | 打字时隐藏光标 | `false` |
| `low_power` | 低功耗模式 | `false` |
| `collect_stats` | 记录鼠标统计 | `true` |
| `app_profiles` | 按程序文件名保存单独设置的项目 | 空 |
| `tap_sound_enabled` | 敲击音效 | `true` |
| `tap_sound_volume` | 敲击音量（0–1） | `1.0` |
| `hover_sound_enabled` | 悬停音效 | `true` |
| `hover_sound_volume` | 悬停音量（0–1） | `1.0` |
| `hover_sound_as_resize_prompt` | 窗口拉伸时播放悬停音效 | `false` |
| `auto_start` | 开机自启 | `false` |
| `fullscreen_overlay_exclusion_executables` | 设置窗口中选择的全屏例外程序 | 空 |
| `always_hide_overlay_executables` | 处于前台时始终隐藏动画光标的程序 | 空 |

### 应用独立配置与光标规则

先打开游戏或程序。在 Curosu 设置的“系统”分区点击“管理应用”，选择正在运行的窗口。找不到目标窗口时点击“刷新列表”。

直接点击“独立配置”，或在已有应用旁点击“配置”，可以分别设置光标大小、不透明度、点击效果、常驻拖尾、转盘、打字隐藏、敲击音效和悬停音效。应用启用常驻拖尾时，长度和粗细可分别自定义或跟随全局。改动自动保存。未指定的项目继续跟随全局值。点击“全部跟随全局”可清空独立配置并保留显示规则。

若需要更改显示规则，在选择窗口后选择一种规则，再点击“添加规则”。

- **始终隐藏** 适用于自带光标的游戏。例如给《英雄无敌 3》的 `Heroes3.exe` 添加该规则后，游戏在前台时，窗口模式和全屏模式都会隐藏 Curosu 动画光标。切换到其他程序后，按新前台程序的规则显示。
- **全屏时仍显示** 沿用原来的“全屏例外”，让播放器等程序进入全屏时继续显示动画光标。已有的全屏例外会自动保留。

配置和显示规则按前台程序文件名生效，同名程序的所有窗口共用一份。可以直接在列表中切换规则，或点击“移除”同时清除该应用的显示规则和独立配置。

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

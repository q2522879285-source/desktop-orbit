<p align="center"><img src="assets/desktop-orbit.svg" width="76" alt="Desktop Orbit"></p>
<h1 align="center">桌面浮环 · Desktop Orbit</h1>
<p align="center">把快捷方式收进屏幕边缘，不把文件塞进文件夹。</p>

<p align="center"><a href="https://github.com/q2522879285-source/desktop-orbit/releases">下载 Windows x64</a> · <a href="https://github.com/q2522879285-source/desktop-orbit/releases/latest">看演示与校验值</a></p>

桌面原有文件留在原处。鼠标靠近主屏左侧会唤出双层浮环；悬停选择分类，外圈滚轮双向循环。离开就收回，平时不占用桌面。应用图标、项目、媒体和文件按各自的分类排列。

## 上手

1. 下载并完整解压 Windows x64 压缩包。想先试用，运行 `DesktopOrbit.exe`；想安装到当前用户，运行压缩包里的 `Install.ps1`。无需管理员权限。升级前请从托盘退出旧版，再运行新版的安装脚本。
2. 进入 Windows 桌面，将鼠标移到主屏左边缘中段；悬停内圈分类，单击外圈项目打开。分类内滚轮循环，右键项目可以换分类。
3. 右键托盘的双弧图标，进入「浮环设置」。左边调分类，右边调图标。安装版默认在 Windows 登录时启动，可以在这里关闭并应用。便携试用不登记开机启动项。
4. 想恢复原桌面图标，托盘选「暂停并恢复」或「退出并恢复」。退出后可运行 `Uninstall.ps1`，它不会删桌面内容或个人排序。

已在 Windows 11 x64 实机验证（含 150% 缩放）。安装包未签名，Windows 可能显示提示；请仅从本仓库 Releases 下载并核对 SHA-256。多显示器的边缘唤出暂以主屏为准。

## 工作方式

应用读取 Windows 桌面显示名称与系统图标，在本机保存分组、顺序和自启设置；不把文件上传、不移动或批量改名。浮环在桌面上工作时会暂时隐藏 Explorer 的原生桌面图标，正常退出恢复。在标准退出之外也设置了进程退出恢复。应用没有账户、云同步或遥测。

## 从源码构建

Windows x64、Rust stable（2024 edition）与 Visual Studio C++ Build Tools（含 Windows SDK）：

```powershell
cargo build --release --locked
cargo test --release --locked orbit_settings::tests
cargo test --release --locked radial::tests
```

## License / Thanks

桌面浮环由 **邪恶红猴子** 扩展，在 [Flybrow/rust-desktop-icons](https://github.com/Flybrow/rust-desktop-icons) 的 [MIT 版本](https://github.com/Flybrow/rust-desktop-icons/tree/bfb29b69c491b8faa0e5cf0e85a969ce2c2fbf54)上开发，保留原作者版权与 [MIT 许可](LICENSE)。本分支的双层弧面交互、排序面板和图标为 Desktop Orbit 实现。

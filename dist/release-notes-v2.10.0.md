## psqc v2.10.0

**交互式选择器新增「当前目录 → 快速创建模板」。** 不用先退出、再记路径、再敲 `psqc pack`：在 `psqc ui` 里按 `F3`，改个名字回车就把当前目录注册成可复用模板。

### 变化

- 列表页新增 `F3`：把**当前目录**（启动 `psqc ui` 时所在的文件夹）导入为模板。
- 导入页可直接编辑模板名；模板 id 由名字自动生成（中文转拼音，例如「我的模板」→ `wo-de-mo-ban`）。
- id 与现有模板或 `%APPDATA%\psqc\templates\` 里的文件重名时，自动追加 `-2`、`-3`……，不会覆盖旧模板。
- 导入页实时显示最终 id；`Ctrl+B` 切换是否把图片、字体等二进制文件一起打包（默认包含）。
- 保存后立即回到模板列表并选中新模板，可直接回车创建工程；模板写入 `%APPDATA%\psqc\templates\<id>.toml`，以后每次启动都能用。
- 导入页、底部提示、成功/失败反馈全部补齐 10 种界面语言。

### 验证

- 新增集成测试：真实扫描临时目录 → 打包 → 注册 → 校验生成的 `wo-de-mo-ban.toml` 与模板 id。
- 46 项单元/集成测试通过。
- `cargo clippy --all-targets -- -D warnings` 通过。
- 导入页在 120×30 终端下渲染通过，中文标题与 `Ctrl+B` 提示正常。
- Windows release 构建、`psqc --version`、`psqc list --search java` 验证通过。

### 安装

Windows 继续提供两个安装包（NSIS / Inno Setup），按当前用户安装到 `%LOCALAPPDATA%\Programs\psqc`，自动写入用户 `Path`，不需要管理员权限。也可以下载对应平台压缩包，解压整个目录后使用。

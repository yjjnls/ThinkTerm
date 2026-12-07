# ThinkTerm（个人维护分支）

本仓库 fork 自 [RoversX/ThinkTerm](https://github.com/RoversX/ThinkTerm)，用于存放个人/团队自用的改动。
不向上游提 PR，`upstream` 仅用于同步。

- 基线：**0.6.8**（`12919663`）
- 许可：GPL-3.0-only（上游原始条款不变）
- 维护者：yjjnls

## 相对上游的改动

### 1. 右侧文件树可整体缩放

作用于文件树的**行高、图标、折叠箭头、缩进**，统一按倍率缩放。

设置界面：**设置 → 字体（排版）→ 展开字号列表 → 最后一行「文件列表大小」**，
0.1 一档，范围 0.8–2.0，重置即交回配置文件。写在 `settings.json` 的
`chrome.right_sidebar_file_scale`，优先级高于配置文件。

配置文件写法（未在设置里改过时生效）：

```lua
return {
  right_sidebar_file_scale = 1.4,   -- 0.8 ~ 2.0，默认 1.0
}
```

- 改动文件：`config/src/config.rs`（新增字段与默认值）、
  `wezterm-gui/src/termwindow/ui/right_sidebar.rs`（度量计算与三处调用）、
  `wezterm-gui/src/termwindow/ui/agent_panel.rs`（复用同一度量）
- 越界与 NaN 会被收敛，不会出现零行高
- 文档：`docs/config/lua/config/right_sidebar_file_scale.md`
- 新增单测：`file_row_metrics_scale_with_the_reader_multiplier`

### 2. Claude 风格主题预设

`contrib/themes/claude.lua`：终端调色板（`colors`）+ 界面配色（`ui_colors`），
对应 Claude 桌面应用的暖黑底与橙色强调。

用法见文件头注释：可整份 `dofile` 引入，也可只复制需要的键。

## 构建

与上游一致，macOS 上：

```sh
./get-deps
cargo update -p openssl-sys   # 本机 Homebrew 只有 OpenSSL 4，0.9.111 不兼容
cargo build --release --no-default-features \
  --features wezterm-gui/vendored-fonts \
  -p wezterm -p wezterm-gui -p wezterm-mux-server -p thinkterm-plugin-server
```

产物在 `target/release/`。Tailnet 相关目标默认不编译（`--no-default-features`），
需要时去掉该参数并加上 `-p thinkterm-tailnet-node`。

## 同步上游

```sh
git fetch upstream --tags
git checkout -B work/<版本> <新 tag>
git rebase work/0.6.8        # 或 cherry-pick 本分支的提交
```

改动集中在两处：配置字段 + 度量函数，冲突面很小。

## 后续计划

- [ ] 图标主题运行时切换（当前 Material Icon Theme 在编译期生成查找表）
- [ ] 文件面板跟随当前 pane 的 SSH 目标（当前绑定到 project 的域）

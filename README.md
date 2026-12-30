# Fast Agent 0.1.3

Fast Agent 是一套 Rust 编码工具。Studio 提供终端、WebUI 和 JSONL 接口，共用项目、会话、模型配置和补丁审阅。批处理 CLI 支持在容器中执行任务和导出补丁。模型服务需要兼容 Anthropic Messages API。

| 入口 | 用途 |
| --- | --- |
| `./fastagent` | 交互终端、单次消息、WebUI、`--rpc` |
| `./bin/fastagent` | 批处理、预算、暂停和恢复、补丁导出 |
| `./bin/fastagent-eval` | 连接外部评测适配器，调度和汇总评测 |

## 准备环境

预编译包面向 Linux x86_64，发布构建使用 glibc 2.39。较旧系统请用下文的源码构建流程。运行 Studio 需要单用户环境、Bash、Git、GNU coreutils、util-linux 和 curl。沙箱优先通过 iproute2 或 ifconfig 启用隔离网络的回环接口，在没有这两种工具的精简系统上可使用已有的 `/usr/bin/python3`。执行工作区命令依赖用户、挂载、进程和网络命名空间，以及递归只读挂载。终端重连功能另需 tmux。

### 使用预编译包

在 Linux 中将压缩包和配套校验文件放在同一目录，首次解压请使用新的空目录。

```bash
sha256sum -c fastagent-0.1.3-linux-x86_64.tar.gz.sha256
tar -xzf fastagent-0.1.3-linux-x86_64.tar.gz
cd fastagent-0.1.3-linux-x86_64
sha256sum -c SHA256SUMS
./fastagent --version
```

### 从源码构建

建议使用 Rust 1.97.1、C/C++ 构建工具、pkg-config 和 GNU tar。首次构建需下载锁文件中的依赖。完整检查另需 rustfmt、Clippy、Node.js 22 或更新版本。在源码根目录执行以下命令。

```bash
bash scripts/check.sh
bash scripts/package.sh
cd release-out
sha256sum -c fastagent-0.1.3-linux-x86_64.tar.gz.sha256
tar -xzf fastagent-0.1.3-linux-x86_64.tar.gz
cd fastagent-0.1.3-linux-x86_64
```

## 第一次使用

从 0.1.2 起，Studio 可选接入 [FastPlugin](https://github.com/ztxz16/fastplugin)。媒体引擎、Node.js 与 FastPlugin 独立部署。由管理员指定 `FASTPLUGIN_CONFIG`、`FASTPLUGIN_CLI` 和 `FASTPLUGIN_NODE` 的绝对路径，重新启动 Studio 后在允许写入的会话中使用。使用 FastLLM Hub 时，在节点服务的环境中配置这些变量并选择 0.1.3。普通对话无需安装媒体组件。

在运行目录执行 `./fastagent`，在终端中输入 `/model 模型ID 服务地址`。可改用下方 WebUI 的「模型配置」填写地址、模型 ID 和可选 API Key。地址应指向运行 Studio 的主机可访问的服务根路径，可带 `/v1`。支持手动填写模型 ID，也可用「获取模型列表」读取 `GET /v1/models`。推理使用 `POST /v1/messages`。

默认工作区是运行目录中的 `work/`。首次试用建议在空项目中选择「只读」，发送“列出项目入口并说明如何运行测试”。之后可切换到审阅模式，查看补丁后再应用。只有在已确认的工作区中使用自动应用。

### 使用 WebUI

在 Linux 运行目录启动服务，保留此终端。

```bash
./fastagent --web 18765
```

在自己的电脑另开终端，包括 Windows PowerShell，执行以下命令。把 `user@host` 换成实际 SSH 登录目标。若 SSH 使用自定义端口，在命令中加 `-p 端口号`。

```bash
ssh -NT -o ExitOnForwardFailure=yes -L 127.0.0.1:18765:/dev/shm/naiveagent-web-18765/http.sock user@host
```

打开 <http://127.0.0.1:18765/>。服务沿用旧版 Unix 套接字名称。每个运行目录请选用不同端口，并同步修改两条命令和浏览器地址。不要将端口转发到公网或多人共享的设备。按 Ctrl+C 可关闭前台服务或隧道。

### 可选功能

- 搜索默认按需启用。使用 `/web off` 可关闭自动联网。搜索词可能发送到第三方搜索服务，请勿包含私密内容。
- 需要网页交互时，在运行目录执行 `bash studio/install-browser.sh` 安装 Chromium 和 Bubblewrap。安装脚本会下载并核对指定组件，已安装组件和离线安装方式见 [Studio 指南](studio/README.md)。
- 部署方可以将 `studio/defaults.example.json` 复制为 `settings/defaults.json`，填写自己的 `base` 和 `name`，重启生效。不要在此文件中写密钥。可选的监控、实时分词及 D37 兼容设置见 [部署配置](studio/README.md#部署配置)。

## FastLLM Hub

在 [FastLLM Hub](https://github.com/ztxz16/fastllm-hub) 的 Agent 工作台安装并打开 FastAgent。托管入口使用原生 Studio，任务、项目和审阅记录按节点保存。当前模型和上下文由 Hub 提供，连接信息仅在进程内使用。Hub 可将支持的 Messages 请求转换到只有 Chat Completions 的引擎。终端与独立 Web 模式仍可直接使用兼容 Messages 的服务。

## 升级与数据

先停止旧 Studio，在独立目录解压并校验新包。迁移时保留 `settings/`、`sessions/`、`runs/`、`projects/`、`work/` 和自定义项目原有路径。已保存的 `settings/model.json` 优先于部署默认值。如果旧版仅使用内置模型，升级后请先配置模型。浏览器组件可重新安装。

运行目录及其备份可能含 API Key、对话和补丁，只允许当前用户访问。请分发原始压缩包，避免将使用过的运行目录打包。模型服务会收到所选任务的相关内容。

[Studio 指南](studio/README.md) · [批处理 CLI](docs/USAGE.md) · [更新记录](CHANGELOG.md)

# Fast Agent Studio

## FastNomas 交互世界

在 FastPlugin 可信配置里加上 `{"engine":"fastnomas","endpoint":"http://127.0.0.1:8007"}`，在 allow 中启用 `world.create` 与 `world.move`。共享机器请同时配置 `tokenFile`。模型可以用文字或已有的 PNG 附件创建场景。

例如“创建清晨松林里的第一人称场景，前进一步，再向右转头，发我三段视频”。每次调用返回一段 24 fps 无声 MP4。Studio 每轮启动独立 MCP 进程，当前一轮共可调用四次媒体工具。请把创建和移动写在同一条消息中。结束后保留附件并释放世界。持续漫游请打开 FastNomas 的 `/demo` 页面。

## 可选图片和视频工具

FastPlugin 可连接独立的 FastH3 视频服务。将 `{"engine":"fasth3","endpoint":"http://127.0.0.1:8010","tokenFile":"/absolute/path/to/video-key"}` 放入可信配置的 engines 数组，在 allow 中启用 `video.generate` 和 `video.animate`。可以只配置视频引擎。要将生成的图片转为视频，同时接入 FastH3Image 或 FastQwenImage。视频工具只接受文字和已经授权的首尾帧图片 ID。

正常会话中可直接说“拍一段黄色纸船在湖面漂动的视频”，或先生成图片，下一轮要求“用上张图作首帧生成视频”。WebUI 提供进度、播放、保存和 ID 复制，终端显示 `runs/turn-*/file-video_*.mp4`。每个 MP4 上限为 32 MiB。图片和视频共享每轮四次调用上限，独立浏览器任务和只读模式均不启用媒体工具。

Linux 宿主可配置 FastPlugin，通过 MCP 调用独立的图片服务。将 `FASTPLUGIN_NODE`、`FASTPLUGIN_CLI`、`FASTPLUGIN_CONFIG` 分别设为 Node 22.16+、FastPlugin 的 cli.mjs 和受信配置文件的绝对路径，再启动 Studio。没有配置时无需安装 Node 或图片引擎。路径由启动者设置，项目和模型没有修改入口。

示例配置为 `{"engines":[{"engine":"fasth3image","endpoint":"http://127.0.0.1:8009","tokenFile":"/absolute/path/to/key"}],"allow":["image.generate","image.edit"]}`。改用 Qwen-Image-2.1 时将 engine 换成 `fastqwenimage`，默认端口为 8008。两者提供相同的图片工具，可在插件配置里二选一。启动引擎时用 `--api-key-file` 指向同一文件。老版 FastLLM 图片服务没有 `/v1/plugin`，不会被识别成 FastH3Image。

在审阅或自动模式请求生图，后续可说“保留背景，把茶壶改成橙色”。WebUI 可预览和下载，终端用户可在运行目录 `runs/turn-*/file-image_*.png` 查找。仅为同一会话最近四张图片提供跨轮编辑授权，每轮最多四次调用。不会自动写入项目，切换会话会隔离附件。只读和独立浏览器任务不开放图片工具。

Rust 终端与本机会话接口。当前版本面向单用户 Linux 开发机。默认项目为运行目录下的 work/，原有会话继续关联这个目录。

## 操作网页

Studio 默认允许模型在普通消息中自动使用浏览器。可以直接发送下面的任一条消息。

```text
搜索 Python 官方文档首页，实际点击 Library reference，告诉我点击后的页面标题和网址。
打开 https://fast-agent.test/ 输入 Rust，点击查询，报告匹配码。滚到页尾读出标记并下载示例 CSV。
```

普通资料查询优先使用 WebSearch。模型拿到本轮用户提供或搜索结果返回的公开 HTTPS 网址后，可以选择 Browser 打开页面。需要动态内容、点击或输入时才启动 Chromium。未打开网页时，模型无须接收完整的操作参数。浏览器在运行 Studio 的 Linux 主机上启动，使用临时配置，不读取电脑里的浏览器或登录信息。

输入框左侧的「＋」中仍可选择「操作网页」。填写网址和任务，点击「填入任务」后可以继续编辑，发送后才会访问网站。「试用练习页」可体验表单填写、点击、滚动和 CSV 下载。

网页、终端及 JSONL 的 `send` 文本均支持 `/browser`。可以直接试用以下任务。

```text
/browser demo 在输入框填 Rust，点击查询，报告匹配码。向下滚动并告诉我末尾标记，下载示例 CSV。
/browser https://docs.python.org/3/ 点击 Library reference，报告新页面的标题和网址。
```

在已安装的开发机目录中可以直接运行以下命令。

```bash
./fastagent '/browser demo'
```

### 使用范围

- 每轮只保留一个活动页面，空闲 45 秒或本轮结束即释放。重新打开后需要重新定位控件，不保留表单或登录状态。需要连续操作请写在同一条消息中。浏览器通过匿名管道连接，不开放调试端口。
- 模型可读取可见文字和控件、点击、填入公开文本、按键、滚动、等待、返回和下载。自动模式的输入文本须来自当前消息并通过公开关键词检查。每次观察都会更新控件编号。仅支持顶层页面，不提供任意脚本、截图、桌面控制或用户浏览器连接。
- 普通消息保留当前项目工具和权限，浏览器进程不能访问工作区。使用浏览器的轮次不会带入后续编码对话的上下文。`/browser` 单独授权本轮浏览器，使用空工作区，不加载会话历史，也不会写入或审批项目补丁。关闭联网时仍可显式使用 `/browser`，此时不回退搜索。
- 打开页面失败，或连续两次发生浏览器运行错误时，本轮停用浏览器。如果联网已启用、搜索可用且还有时间和次数，会要求模型生成公开关键词，回退到普通搜索。界面会提示切换。权限拒绝和过期控件不会触发回退。搜索结果只能提供资料，不能完成实际点击或下载。
- 仅代理当前页面同源的公网 IPv4 HTTPS GET 请求，默认端口 443，单次资源上限 5 MiB。重定向仍受同源限制。页面不能直接访问主机网络，不转发浏览器凭据。依赖登录、POST、跨域静态文件、图片、音视频、弹窗或 iframe 的网站可能不完整。请勿输入密码、令牌或私有网址。练习页由本机提供，使用模型时仍需推理 API。
- 审阅或自动写入模式可下载，每轮最多 3 个附件，每个最多 5 MiB。只读模式不提供下载。文件保存在服务端对应的 `runs/turn-*/` 目录，不进入项目。在聊天中点击文件名可另存到当前电脑。下载接口要求活动会话包含对应附件，并会检查文件大小和摘要。请按不受信任文件处理。
- 浏览器依赖外层 Bubblewrap 容器。宿主环境不能挂载嵌套的 proc 文件系统，使用单进程 Chromium，禁用内层 Chromium 沙箱。外层隔离用户、进程、网络和文件系统，只读挂载运行库和浏览器程序，挂载独立的临时下载目录。没有容器组件时直接报错。请勿直接在宿主机上复用内层启动参数。

### 在其他 Linux 主机安装浏览器组件

在 Linux x86_64 的 Studio 运行目录中安装。需要 Bash、curl、tar、unzip、sha256sum、Chromium 系统依赖和用户命名空间。运行目录已经包含 `bin/studio` 与 `bin/studio-box.sh` 时，可用以下命令添加组件。安装程序按 SHA-256 核验 Chrome for Testing 和包含静态 Bubblewrap 的 Codex 发行包，只从后者取出 Bubblewrap，已有目录不会被覆盖。

```bash
# 在解压后的运行目录安装组件
bash studio/install-browser.sh
# 以下为可选的源码验证步骤。先将 SRC 设置为源码根目录的绝对路径。
cargo run --manifest-path "$SRC/studio/Cargo.toml" --release --locked --example browser_smoke
# 可选，额外等待 47 秒检查闲置回收和重新打开
cargo run --manifest-path "$SRC/studio/Cargo.toml" --release --locked --example browser_smoke -- --idle
node "$SRC/studio/tests/browser_ui.mjs"
```

安装程序也接受两个本地参数，顺序为 Chrome Headless Shell Linux64 的 ZIP 包和 Codex Linux x64 的 TGZ 包。具体版本及校验值见 [安装脚本](install-browser.sh)。浏览器测试运行真实浏览器，使用内置练习页，无需推理服务。

## 联网搜索

输入框左下方依次是添加、联网模式和工作区权限。模型与思考强度位于右下方，靠近发送按钮。点击地球按钮可切换联网模式，终端内输入 `/web` 可打开菜单。模式随会话保存，默认为「自动联网」。

| 模式 | 终端与网页命令 | 行为 |
|---|---|---|
| 不联网 | `/web off` | 普通消息禁用自动搜索和浏览器，适合处理私有代码和敏感资料。 |
| 自动联网 | `/web auto` | 普通本地任务优先直接处理。公开资料优先搜索，按需打开网页。 |
| 每轮搜索 | `/web force` | 普通消息先要求模型生成公开关键词并尝试搜索，再按需使用浏览器。网络故障时允许离线继续。 |

输入 `/web 问题` 可单独要求本轮搜索，即使会话模式为关闭，下轮仍按原模式执行。排队消息采用会话模式，执行期间不能切换模式。终端还支持 `/search 关键词`，由用户直接发起检索，打印结果且不调用模型。示例可在开发机 Fast Agent 运行目录中执行。

```bash
./fastagent '/web auto'
./fastagent '查询 Python 最新的稳定版本并给出官方链接'
./fastagent '/web 查询 SQLite WAL mode site:sqlite.org，简述用途并附来源'
./fastagent '/search 向量数据库'
```

搜索由运行 Studio 的 Linux 主机发起，无需搜索 API Key。每轮最多 3 次，每次最多 5 条公开结果摘要，支持 `site:域名`。首先请求 Yahoo! JAPAN，失败或没有可用结果时尝试 Bing，每个来源的请求超时设为 5 秒。搜索服务可以看到查询词及请求来源，敏感信息过滤无法识别所有私有数据。命令沙箱仍不能联网。结果可能被限流、过时或与问题不符，重要信息请打开原链接核对。

**断网处理**　两个来源都请求失败时，当前轮移除搜索工具并提示模型基于已有信息继续。相同安装目录内的其他会话和终端共享 120 秒暂停时间。到期后下次有搜索需求时自动重试，没有后台探测。关键词被拒绝或搜索正常返回空结果不会触发全局暂停。模型 API 仍须可达，直接使用 `/search` 时搜索失败会返回错误。

**JSONL 接口**　用 `{"method":"web_mode","params":{"text":"auto"}}` 修改活动会话。读取 `state` 中的 `thread.web_mode` 和 `web_delay`（剩余暂停秒数）。`send` 默认使用会话设置，`params.web_search` 支持单轮覆盖值 `"off"`、`"auto"`、`"force"`，兼容旧布尔值，true 表示强制，false 表示关闭。

## 工具行为

如果用户写明相对路径，新文件却落在更深一层目录，且指定位置确实不存在，Studio 会提示助手核对用户要求和实际路径。检查只提供线索，不会替用户移动文件。

在审阅和自动写入模式下，同一轮各命令可以复用 `/tmp` 中的临时脚本。下一轮会使用新的目录，临时文件不进入补丁。各命令的进程和回环网络仍相互隔离。工具 `Write` 可创建文件，或替换模型上一轮完整读取过、写入时内容仍一致的小文件。局部修改优先用 `Edit`。控制器对已截断的工具参数会丢弃整批调用并提示重试。网络流意外断开仍会报错。

## 项目文件夹

侧栏「项目」旁点「添加项目」。选择「打开文件夹」可逐层浏览，也可以粘贴开发机上的 Linux 路径并按 Enter，核对后点「打开项目」。使用「新建文件夹」时先选择父目录，再输入新名称并点「创建并打开」。打开已有目录会直接关联原路径，不移动原文件。新项目默认采用审阅权限。

点击侧栏的项目名切换项目，点击项目旁的「＋」在该项目内新建会话。恢复历史会话会自动回到它的项目。会话的文件引用、任务快照、应用和撤销都绑定原目录。操作前请核对顶部项目名，悬停可见完整路径。选择包含其他项目的父目录时，它的子目录也属于这次工作范围。网页标签页和终端共用一个活动会话，执行期间不能切换项目。

文件夹选择器默认提供运行目录内的 projects/ 和 work/。还可在运行目录的 settings/project-roots.json 配置允许浏览的绝对路径数组，例如 `["/srv/projects"]`。请选根目录下具体的项目文件夹。隐藏目录、符号链接和服务内部目录不可选择。项目映射保存在 settings/projects.json，迁移时请与 sessions/ 和 runs/ 一起保留。模型配置由全部项目共用。

## 部署配置

新安装默认没有模型。通过 WebUI 的「模型配置」或交互终端的 `/model 模型ID 服务地址` 选择服务，即可开始使用。对单一部署，也可在运行目录中创建 `settings/defaults.json` 并重启 Studio。

```bash
mkdir -p -m 700 settings
cp -n studio/defaults.example.json settings/defaults.json
```

请先编辑示例，填写实际服务地址和模型 ID。下例含所有可选字段。

```json
{
  "base": "http://127.0.0.1:8000",
  "name": "your-model",
  "metrics_url": "http://127.0.0.1:9100/metrics",
  "tokenizer": "/opt/models/your-model/tokenizer.json",
  "d37_compat": false
}
```

- `base` 和 `name` 为必填项。已保存的 `settings/model.json` 优先。变更部署默认值后，如需切回默认服务，点击「恢复默认模型」并保存。此操作清除已保存的密钥。
- `metrics_url` 为可选的 SGLang Prefill 指标地址。省略时使用有效 Prefill 估算。地址不能含密钥或查询参数。
- `tokenizer` 为服务对应的本机分词器绝对路径。省略时可看到已完成请求的平均生成速度。
- `d37_compat` 默认为 `false`。旧版内置 D37 部署在迁移时应设为 `true`，以跳过历史思考内容回放并启用空白循环保护。
- 以上三项仅在模型 ID 和服务根地址都匹配时启用，地址末尾的 `/v1` 可省略。切换模型后，Studio 不会复用无关的指标和分词器。密钥请在 WebUI 中单独配置。

## 会话与模型

新建会话时可先命名，留空时第一条消息会成为标题。同一项目的会话共享文件，各自保留对话、待审阅补丁和撤销记录。悬停会话并点击归档图标，或在右上角「…」选择「归档会话」。左侧「已归档」支持搜索和恢复。正在运行的会话需先结束任务。

左下角「模型配置」、输入框下的模型菜单和 /model 都可以打开配置。填写开发机可访问的 Messages API 根地址，可带 /v1，支持手填模型 ID 或「获取模型列表」。列表来自 GET /v1/models，推理使用 POST /v1/messages。保存后，同一工作区的网页和终端从下一轮起使用新配置。请确认服务有权接收会话历史和代码。

可选 API Key 使用 x-api-key 请求头，仅支持 HTTPS 或带端口的本机回环服务。配置明文保存在运行目录 settings/model.json，仅当前用户可读写，请勿复制到 work 或发布包。留空默认保留同地址的密钥，移除密钥或更换地址后不再沿用。自定义服务沿用当前上下文预算。平均速度使用服务返回的用量计算，未加载对应分词器时不显示实时速度。

## WebUI

在 Linux 运行目录执行下列命令，前者用于启动后台服务或检查已有服务。需要前台运行时用第二条，二选一。

    ./fastagent --web-start
    ./fastagent --web 18765

服务只监听当前用户可访问的 Unix 套接字。使用 SSH 将它转发到个人电脑回环地址。

    ssh -NT -o ExitOnForwardFailure=yes -L 127.0.0.1:18765:/dev/shm/naiveagent-web-18765/http.sock user@host

浏览器打开 http://127.0.0.1:18765/ 。Windows 可在 PowerShell 执行上述 SSH 命令。请勿转发到局域网或在多人共用的电脑上运行。本机能访问该端口的进程可以操作工作区。网页要求匹配的 Host、Origin 和自定义请求头，无公共注册或密码登录功能。

默认打开新任务页。左侧继续既有会话，Ctrl+K 搜索，Alt+N 新建。输入 @ 引用路径，输入 / 打开命令菜单，Shift+Enter 换行。运行中按 Enter 补充要求、Tab 排队、Esc 中断。右侧审阅支持确认写入或撤销上次写入。网页沙箱、补丁、会话与终端共用。一个工作区同一时刻只能运行一个任务，多个标签页跟随同一活动会话。终端运行期间网页不能接管，需先在终端中 /exit。

后端将 html、CSS 和 JS 编译入二进制，无需 Node 或外部静态资源。网页经 POST /api/call 调用同一个会话引擎，POST /api/watch 以 NDJSON 推送公开增量和状态变化，断线后通过 snapshot 重新同步。关闭网页或断开隧道不会停止已提交的任务。Web 服务重启后可以查看已保存的会话，尚未完成的工具不会自动重跑。

## 流式进度

文字回复在生成时显示。编写或修改文件时，预览只展示正在生成的代码末尾、文件名和行数，命令预览在实际执行前出现。临时预览不会写入会话记录。连续的工具调用会合并成可展开的摘要，点击某一步可以查看具体命令、截取的输出和退出码。终端用 Ctrl+O 展开。

订阅 `/api/watch` 的客户端可从 delta 和 progress 事件读取 draft。delta.text 按 UTF-8 字节 offset 追加，progress 不追加正文。draft 是可替换的预览，不能据此执行命令或认定文件已写入。断线后以 snapshot 返回的 text 和 draft 为准。JSONL 事件名称为 tool_preview。服务端不会推送内部推理内容。

### 实时速度

对话的下方状态栏同时显示当前请求的实时速度、本轮单流平均速度和 Prefill。暂停生成时实时速度显示横线。切换会话或重新连接会恢复对应会话最后一轮的记录。网页版可悬停在历史回答的耗时上查看当轮速度。

生成中，工作进程在后台用已配置的 tokenizer.json 对当前请求的输出片段分词，约每 0.56 秒更新一次估算值。实时速度取最近一个窗口的生成速率，不计其他会话。分词窗口边界和工具格式会带来估算偏差，每次请求完成后使用接口返回的输出 token 数校准。若无法加载分词器，仍使用已完成请求计算均速。

均速等于本轮各请求的解码 token 数之和除以各自解码时长之和。每次请求扣除首 token，从第一个内容块开始计时，到该次响应结束为止，排除排队、Prefill 和工具执行时间。

Prefill 只计算未命中缓存的 token。NaiveSGLang 的耗时取 P 端 prefill_forward，包含分块前向。按相邻样本的请求数、新计算和缓存 token 数与接口 usage 核对，数据不匹配时跳过。NaiveInfer 或本轮开始时无法取得这些计数器的服务会显示带 ≈ 的估算值，分母为发出请求到首个内容块的时间，包含排队和传输。两种统计独立，均不计入解码均速。任务完成后按匹配请求累计 token 和时间，鼠标悬停在 Prefill 上看匹配数。缺失时显示横线。分词器路径和指标地址见[部署配置](#部署配置)。历史速度仅保存在新任务的 result.speed 中。

## 工作区权限

点击输入框左下角的权限按钮，或在 Web 和交互终端输入 `/permissions`。权限按会话保存，恢复会话会恢复对应权限。旧会话和新任务默认使用审阅模式。任务运行中不能切换。

| 模式 | 命令 | 工具和写入范围 |
| --- | --- | --- |
| 只读 | `/permissions read` | 只能 Read、Search 工作区快照和本会话待审阅的文件。禁止 shell、编辑、应用和撤销。 |
| 审阅后写入 | `/permissions review` | 在隔离副本编辑和测试，审阅并确认补丁后写入 work/。 |
| 自动写入 | `/permissions auto` | 单独确认后，本会话正常完成的改动自动写入 work/，包括删除文件。可撤销最近一次写入。 |

自动写入只适用于可信任务，不保证每轮都运行过测试。有旧补丁时请先审阅并应用，或另开任务。未正常完成、已知验证失败或工作区冲突时，有改动的任务会退回审阅。撤销也会退回审阅。自动写入不授予宿主机 shell 权限。

命令可通过 localhost 测试同一条命令启动的临时服务。每条命令使用独立网络命名空间，无法从个人电脑访问这个临时端口。清理后台服务时建议用 EXIT trap 保留测试退出码。检查工具仅在命令输出中发现 Python 异常堆栈时提示风险，仍保留原始退出码。

## 终端用法

    ./fastagent --attach
    ./fastagent
    ./fastagent '请阅读 README 并总结项目'
    ./fastagent --rpc

在 SSH 会话中推荐 --attach，使用该工作目录独立的 tmux 服务。按 Ctrl+B，松开后按 d 可暂离，再执行同一条命令即可回到原来的界面。/exit 退出。普通 ./fastagent 不依赖 tmux，连接关闭后不保证继续执行。会话启动和完成时保存。普通终端意外断开后不会重跑受打断的命令。

| 操作 | 按键或命令 |
| --- | --- |
| 发送、换行、翻阅输入历史 | Enter、Alt+Enter 或 Ctrl+J、↑↓ |
| 命令和文件名补全 | / 或 @，方向键选择，Tab 补全 |
| 处理中补充要求、排队、取回排队消息 | Enter、Tab、/unqueue |
| 中断本轮 | Esc |
| 查看工具结果、滚动、回到底部 | Ctrl+O、PgUp/PgDn、End |
| 审阅和应用 | Ctrl+D 或 /diff，查看后按 y 确认 |
| 撤销最近一次写入 | /undo，查看后按 y 确认 |
| 新建、选择会话 | /new、Ctrl+R 或 /resume |
| 列出项目、打开已有文件夹 | /projects、/project 路径 |
| 新建项目目录并打开 | /mkdir 文件夹名称或完整路径 |
| 归档、查看和恢复 | /archive、/archived、/restore 会话编号 |
| 查看或切换模型 | /model、/model 模型ID [服务地址] |
| 查看状态、切换思考强度 | /status、/effort |
| 旧的独立入口 | ./fastagent --legacy，需保留 agent-legacy 和旧二进制 |

近期对话会带入下一轮，最多 20 组、约 32 KB。历史工具输出和模型内部推理不会作为对话回填。每轮从 work/ 建立临时 Git 快照，恢复该会话待审阅补丁，隔离运行工具。确认写入时要求补丁哈希和工作区基线匹配。外部更改导致冲突时可 /new 从最新文件开始，旧会话仍保留原补丁。中断会丢弃本轮临时副本和排队消息。

本机 sessions/ 含对话、计划、命令摘要和部分工具输出。runs/ 存放每轮检查点及补丁。首次可导入旧版 runs/current 对应的最近一轮，之后两个入口分别存储。多个会话共享实际的 work/，同一时间只允许一个前台进程。不要在输入、工具输出或工作目录中存放密钥。快照遵守 Git 忽略规则并额外排除常见环境文件、部分构建目录和密钥扩展名。工具使用独立的 Linux 命名空间和临时目录，无外网。仅用于可信单用户环境。

## 客户端协议 v1

终端和 JSONL 适配器使用同一个 Rust Engine。Web 后端或 Tauri 可启动 ./fastagent --rpc 作为常驻子进程。保持 stdin 打开，每行一个 UTF-8 JSON 对象。读取 stdout 时同时处理响应和事件。没有开放网络端口。外部客户端应自行负责访问控制、隔离和连接管理。

    {"v":1,"id":1,"method":"state"}
    {"v":1,"id":2,"method":"send","params":{"text":"写一个 hello.py 并运行"}}
    {"v":1,"id":3,"method":"steer","params":{"text":"请用中文输出"}}
    {"v":1,"id":4,"method":"diff"}

响应包括同一个 id 和 result 或 error。send 的响应仅表示已启动，完成以 finished 为准。事件带 v、event、seq、thread。seq 在当前进程内递增。第一次连接、重连或发现缺失事件时使用 state 拉取快照，包括会话 items、正在输出的 text、busy、activity、queued、steering、工作区、模型和 seq。进程退出后不支持按旧序号重放。stdin 关闭时等待在途任务结束，提前终止需显式 interrupt。

| 方法 | params | 说明 |
| --- | --- | --- |
| state / threads / files | 无 | 当前快照、会话摘要列表、文件名 |
| projects / folders | 无 / {"path":"目录路径"} | 已注册的项目和可浏览的子文件夹 |
| project | {"id":"work"} 或 {"path":"项目路径","create":false} | 切换或打开项目，create 为 true 时新建目录 |
| new / resume | 可选 {"text":"标题"} / {"id":"chat-..."} | 新建或切换 |
| archive / restore | {"id":"chat-..."} | 归档或恢复指定会话 |
| archived | 无 | 列出已归档的会话 |
| model / configure | 无 / {"base":"服务地址","name":"模型ID","revision":"上次读取的版本"} | 读取或更新工作区模型，不返回密钥 |
| send / steer / queue | {"text":"..."} | 开始、在步骤边界补充或追加下一轮。每类待处理消息各一条 |
| unqueue / interrupt | 无 | 取回队列文本或中断 |
| effort | {"text":"low"} | low、adaptive、high、max、off |
| permissions | {"text":"review"} | read、review、auto。启用 auto 还须传 confirm=true。返回的 state.thread.permission 表示当前权限。 |
| diff | 无，或 {"undo":true} | 返回 patch 和 change，撤销时返回上次写入的原始补丁 |
| apply / undo | {"confirm":true,"hash":"..."} | 用户审阅后提交对应 change.hash。撤销后原补丁可再审阅 |

常用事件顺序为 started、model_start、delta、usage、tool_start、tool_end、summary、finished。一个任务可以多次调用模型和工具。delta.text 为公开片段，summary.answer 是最终回答，不能再作为增量拼接。工具事件提供 name、label、plan 以及 ok、exit、ms、preview。steered 表示已经消费一次补充。额外事件包括 opened、effort、queue、unqueue、steer、workspace 和 error。finished 后按需拉取 state，尤其要处理排队任务立即开始的情况。

## 构建和部署

参阅[安装与升级](../README.md)。使用 `bash scripts/package.sh` 生成 Linux 包，解压后使用运行目录中的 `./fastagent`。启动器需要 `bin/studio` 和 `bin/studio-box.sh`。如需保留原有 `./agent` 命令，可以在该目录添加指向 `fastagent` 的软链接。

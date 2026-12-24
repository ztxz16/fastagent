# 批处理 CLI 与评测工具

在 Linux 解压后的运行目录执行以下命令。Studio 启动器位于根目录，批处理 CLI 位于 `bin/`。CLI 独立读取服务配置。请按实际情况改写示例地址和模型 ID。

```bash
sha256sum -c SHA256SUMS
agent="$PWD/bin/fastagent"
"$agent" --version
./bin/fastagent-eval --help
export FASTAGENT_BASE_URL=http://127.0.0.1:8000
export FASTAGENT_MODEL=your-model
```

模型端点需支持 Messages API。需要鉴权时用 `FASTAGENT_API_KEY`，请通过可信的环境配置工具注入密钥。使用 HTTPS 或带端口的本机回环地址。服务地址和模型也可用 `--base-url` 和 `--model` 指定。为兼容旧脚本，未设定的 `FASTAGENT_BASE_URL`、`FASTAGENT_MODEL`、`FASTAGENT_API_KEY` 分别回退到同名的 `NAIVEAGENT_*` 变量。

## 日常任务

下面的命令假设 Linux 主机已有 Docker、干净 Git 仓库及准备好依赖的本地镜像。容器中要有 sh、Git、awk、GNU coreutils、可用的 `realpath`、`timeout`、`base64 -w0`，工作目录 `/workspace` 初始为空。可改用 `--runtime podman`。当前验收实测的是受信控制器和 AGS，Docker 与 Podman 的完整生命周期仍需在有对应引擎的机器上检查。

```bash
repo=/path/to/clean-checkout
image=project-dev:local
out="$HOME/agent-runs/$(date +%Y%m%d-%H%M%S)"
"$agent" --image "$image" --repo "$repo" --out "$out" \
    --durable --strict-exit --require-patch --review \
    '修复空表导入，保留已有接口，补上回归测试。'
```

- **只读分析** 用 `--read-only`。只提供 Search 和 Read，拒绝模型发起的 Bash、编辑和其他工具。容器准备及内部 Git 检查仍要在隔离副本中执行。大于 32 MiB 的文件和符号链接路径不进入 Read。
- **常规修改** 默认按 40,000 生成、400 万逻辑输入、90 次调用、1,800 秒限制。`--context` 默认 85,000，是压缩目标。额度根据服务 usage 和请求前估计管理，包含缓存读取。缺少匹配分词器时可能提前停或单次输入超估。模型专用窗口上界按 196,608 计算，较小模型请下调上下文及生成额度。
- **较长任务** 这次留出实验使用 `--effort low --max-output 128000 --max-input 12000000 --turns 224 --seconds 1800 --context 115000 --review`。追加的八题用 `--context 180000 --max-input 24000000`，其余不变。这些是实验上限，普通任务先用默认值。`--review` 最多自检一次，与压缩独立。两者共享原来的总预算。
- **工具** 可以一次发起多次独立读取，最多四个连续 Read 合并为一次控制器调用，按原顺序返回。文件更新检查旧内容和读到的内容摘要。Bash 是隔离副本内的通用命令，每次从根目录新开 shell，不能依赖上次的 cd 或 export。它拥有容器内写权限，不能靠提示词保证文件级只读。
- **长日志** Bash 超限时展示头尾和 Recall 引用。每个会话只缓存最近十份受限输出。引用只在本进程有效。AGENTS.md 除根目录外，对文件工具还会检查目标目录链，内容按长度限制。自由 Bash 不能保证自动发现所有相关子目录规则。

## 暂停、补充、恢复

使用 `--durable` 才启用私有日志和检查点。会话目录包含需求、代码补丁和路径，请放在用户独占的本机目录，禁止提交或公开上传。保存检查点有额外文件系统和容器往返成本。无人值守评测默认关闭此选项。

另一个终端中可查看状态并向同一个目录提交控制操作。下面各行是独立操作。

```bash
"$agent" inspect "$out"
"$agent" steer "$out" '只改库，不改 CLI。'
"$agent" pause "$out"
"$agent" cancel "$out"
```

暂停、追加要求和取消在下一次操作边界生效。已经发出的 HTTP 或命令可能要等待返回。暂停后先等 `summary.json` 写完并确认 `stop` 为 `paused`。取消会结束该次任务。中途改需求将跳过旧批次的剩余动作，已经生效的改动仍需核对。每类控制请求最多有一个待处理文件。

```bash
next="$out-next"
"$agent" --image "$image" --repo "$repo" --out "$next" \
    --resume-from "$out" --strict-exit --require-patch --review
"$agent" replay "$next"
```

已完成的持久任务也可以在这个命令末尾加新需求。恢复要使用新的输出目录、相同基线、镜像标识、模型、服务、读写策略、补丁要求和预算。建议固定镜像摘要，保持其余参数一致。进程重启后只恢复任务原文、变更、用量和检查点元数据。旧测试标为历史。临时进程、忽略文件、模型推理和原始回显不会随之恢复。

日志逐条核验顺序与校验值。`replay` 只读最后可验证的状态，不执行模型和命令。一个来源只允许成功接续一次。遇到 `operation_unknown` 应先检查人工可核对的工作区和补丁。写操作的传输异常或控制器 125 状态会停止后续动作，尽量保留当前补丁。遇到日志截断、必需工件缺失、工作树无法重建或有不确定在途操作时拒绝直接续跑。此版本采取保守恢复策略，尚不自动判定断电时最后一条命令是否已经生效。v0.2 的记录只能查阅，不能导入续跑。

## 审查与应用

检查 `answer.md`、`change.patch`、`summary.json`，并在独立工作区复验。报告中的 `verification` 是对识别到的测试命令和输出的保守归类，可能漏掉自定义脚本。它不能替代独立判分。`delivery=reported` 表示模型报告完成且交付条件满足，不能据此推断未测试的行为。

```bash
"$agent" apply "$out" "$repo"
# 仅在确认要应用到该干净仓库时运行下一行
"$agent" apply "$out" "$repo" --confirm
```

两次都检查摘要、基线、工作区干净状态和补丁适用性。第一条只检查和展示统计。第二条修改目标文件，不提交、不推送。需使用自己信任的会话目录和目标仓库，检查与实际应用之间应避免其他程序同时编辑。AGS 预装兼容快照可能与本地 HEAD 不同，会被拒绝。

默认退出码兼容旧脚本。启用 `--strict-exit` 后，正常交付为 0，运行错误为 1，参数错误为 2，部分交付为 3，暂停或执行结果不明确为 4，取消为 130。预算触顶时仍会尝试导出补丁。调用方需要同时检查 `stop`、`artifact`、`delivery` 和 `verification`。

## 嵌入 Rust 程序

`fastagent::run(Args)` 组装内建后端。`fastagent::run_with(Args, &dyn Provider, &mut dyn Sandbox)` 用调用方提供的模型和隔离执行器。约定见 源码中的 `src/client.rs`、`src/sandbox.rs` 和 `src/store.rs`。自定义 Sandbox 必须保证所有命令在同一隔离工作区执行，落实时限和回收。禁止在宿主直接执行真实模型的任意命令。

从标准输入输出接入仍使用原有单行 JSON 协议。控制器元数据、历史分数、判分结果、参考答案不能发给 agent。`fastagent-eval --resume` 只处理未完成的批次，和单会话 `--resume-from` 分开。

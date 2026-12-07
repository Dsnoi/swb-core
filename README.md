# swb-core

《影之诗：超凡世界》（Shadowverse: Worlds Beyond）的 Rust 对局引擎，带 Python 绑定和批量自博弈环境，用于强化学习训练和搜索。

> [!WARNING]
> **活跃开发提示**：本项目处于持续高频迭代阶段，引擎接口、规则包结构（`bundle.json`）、观察格式、动作编码及单卡规则实现随时可能发生**破坏性变更（Breaking Changes）**，且部分卡效仍在逐卡对照核验中。不保证向后兼容，生产或正式赛事场景请慎重使用并自行锁定 commit / 规则包哈希。

> [!IMPORTANT]
> **非官方与版权声明**：本项目为独立社区开源研究项目，与 **Cygames, Inc.** 及《影之诗：超凡世界》（Shadowverse: Worlds Beyond）官方组织、开发或运营团队**无任何关联、合作或背书关系**。《影之诗：超凡世界》的游戏规则、卡牌名称、卡牌数值与文本等相关知识产权及版权均归 **Cygames, Inc.** 所有。

## 来源

本项目基于 [SWB-RL](https://github.com/jacklee12312/SWB-RL)（作者 jacklee12312，MIT License）改进和优化而来。最初的版本从 SWB-RL 的 Python 引擎逐位移植，RNG 调用顺序、状态指纹和 112 维动作掩码都和上游一致，并用逐步差分做过验收。之后经历了第 9、10 弹扩展、按客户端行为修正规则、新增观察格式、批量环境和搜索模块等改动，现在和上游的代码差异已经很大。

许可证沿用上游的 MIT，见 [LICENSE](LICENSE)。

## 性能

测试机器为 AMD Ryzen 7 7800X3D（8 核 16 线程）。两边使用相同的 7 副 QR 牌组，每步从合法动作中随机选一个，不含网络推理：

| 并行度 | swb-core（obs_v3 训练路径） | SWB-RL obs v1 | SWB-RL obs v4.1 |
| --- | --- | --- | --- |
| 1 | 68–72k 步/秒 | 1,544 步/秒 | 423 步/秒 |
| 16 | 约 55 万步/秒（约 6,200 局/秒） | 约 1.36 万步/秒（约 150 局/秒） | 约 3,840 步/秒（约 43 局/秒） |

- swb-core 用 `BatchEnv` 常驻线程池；SWB-RL 用 16 个独立进程。
- 单核只算合法掩码、不编码观察时约 10 万步/秒；复制一个对局状态约 1 µs。
- 两边的观察格式不同，规则版本也不完全相同，所以只能看作量级对比。这些数字也不代表训练闭环的吞吐。

## 数据

| 文件 | 内容 |
| --- | --- |
| `data/bundle.json` | 982 张卡的定义和结构化规则树（`swb-core-bundle/1`）。修改规则时直接编辑这个文件，`tests/bundle.rs` 负责校验。 |
| `data/catalog.json` | 可收集卡（887 张）、训练排除名单及其规则、可训练卡（886 张）。 |
| `data/decks/fixtures.json` | 7 副国际服 QR 固定牌组。 |

卡牌名称和游戏内容的相关权利归原权利人所有。

## 构成

| 模块 | 内容 |
| --- | --- |
| `src/mt.rs` | 和 CPython 3.12 `random.Random` 逐位一致的 MT19937。 |
| `src/bundle.rs` | 加载 `data/bundle.json`，直接解释其中的规则树。 |
| `src/state.rs`、`src/val.rs` | 扁平状态。 |
| `src/engine/` | 规则执行：命令分发、出牌、效果解释器、事件队列、触发与纹章、死亡结算、回合流程。 |
| `src/fingerprint.rs` | 确定性状态指纹。 |
| `src/env.rs` | 动作编码、合法掩码、墓地翻页和截断。 |
| `src/obs.rs` | `uint8` 观察：obs_v2（896 B）、obs_v3（1024 B）和 oracle 观察（256 B）。 |
| `src/batch.rs` | 常驻线程池批量环境，结果直接写入调用方的缓冲区。 |
| `src/search/` | 确定化、回合规划、PIMC 教师、跨对局 GPU 批量叶子评估、数据生成。 |
| `src/py.rs` | pyo3 接口：单局 `Game` 和批量 `BatchEnv`。 |

## 构建

需要 stable Rust（开发时使用 1.97）和 Python 3.12。

```powershell
cargo build --release --features python
Copy-Item target\release\swb_core.dll python\swb_core.pyd
```

Linux 上复制的是 `target/release/libswb_core.so` 到 `python/swb_core.so`。也可以用 `maturin build --release`。

不带 `python` feature 的构建会覆盖同名的动态库，所以复制要紧跟在 Python 构建之后。

## 测试与基准

```powershell
cargo test --release                     # bundle 与卡目录一致；2000 局随机构筑能跑完且可复现；MT19937 与 CPython 一致
python -B tools\selftest.py              # pyo3 接口和 clone 独立性
cargo run --release --example bench -- data\bundle.json data\decks\fixtures.json 3000
python -B tools\batch_bench.py --envs 2048 --threads 16
```

## Python 用法

```python
import swb_core
swb_core.load_bundle("data/bundle.json")
g = swb_core.Game(deck_a_ids, class_a, deck_b_ids, class_b, seed)
g.reset(seed)
mask = g.mask()          # bytes[112]
g.step(action)           # (reward, terminated, truncated)
h = g.clone_game()       # memcpy 级复制

env = swb_core.BatchEnv(pairs, seeds, threads=16)
obs, mask = env.reset()  # uint8，扁平 [N*OBS_SIZE] / [N*112]
obs, mask, rew, done, dp = env.step(actions_int64)
# 零分配：预先分配 numpy 缓冲区，原地写入
env.step_into(actions_int64, obs, mask, rew_f32, done_u8, dp_u8)
# 训练路径：obs_v3 + oracle + 防循环掩码
env.step_rl_into(actions, obs_v3, oracle, mask, reward, done, decision_player)
```

## 许可证

MIT，见 [LICENSE](LICENSE)。

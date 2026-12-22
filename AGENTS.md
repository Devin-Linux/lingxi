# Agent 入口

**任何 AI agent（ZCode/Claude/其他）在本仓库工作前，先完整读一遍
[docs/AGENT-DOC-RULES.md](docs/AGENT-DOC-RULES.md)**——文档工作哲学
（只记规划+为何+撤除原因）、文档分工检索线、写作纪律、勿合回纪律。

- 动文档：按守则的精简体与三落点纪律执行。
- 动代码：另读 README「环境红线」+ docs/DEVELOPMENT.md §3 各层改动清单。
- git 只 commit 不 push——该约束**仅限 Linux master 侧**（发布另须主人明示）；
  **win-main 侧每轮 commit + push，但 push 仅限家里局域网时**（SSD 中心仓库
  只在家庭内网可达；不在家只 commit，回内网后补 push——不 push 则中心仓库
  收不到 win 改动，Linux 吸收轮无从做起）；提交信息=中文要点列表。

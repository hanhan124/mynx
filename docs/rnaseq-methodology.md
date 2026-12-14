# Mynx RNA-seq 方法与可复现性说明

RNA-seq 子功能以用户提供的 `rnaseq_DE_heatmap.R` 为分析契约，并将可调整参数映射到界面。统计实现沿用 Bioconductor 的 DESeq2、edgeR 和 ComplexHeatmap；界面只收集配置，R 引擎负责计算和导出。

## 数据与设计约束

- 差异分析输入必须是每个样本的原始整数 gene-level counts。TPM、FPKM 和已经按库大小缩放的矩阵用于展示时可以另行导入，但不能作为 DESeq2/edgeR 的差异分析输入。
- 每个比较明确写出 `case` 与 `control`，log2FC 的方向为 case 相对 control。
- 默认按每个比较分别路由：两组样本数都至少为 2 时使用选定的 DESeq2 Wald、edgeR quasi-likelihood 或 limma-voom；任一组只有一个样本时使用固定 BCV 的 edgeR exploratory 路径。样本列数不等于独立生物学重复数，用户必须自行确认独立性。
- 固定 BCV 使用 `dispersion = BCV²`，该路径的 P 值只用于探索性候选排序；BCV 是假设值，不能替代独立生物学重复。界面中的 0.01 仅表示近似纯技术变异假设，不能作为将技术重复视为独立样本的依据；技术重复应按实验设计先合并。即使两个组都有重复，用户显式强制固定 BCV 时也按探索性结果展示。
- 固定 BCV 路径不建模批次；在批次校正开关启用且当前比较涉及多个批次水平时，该比较会停止并要求研究者决定是否有科学依据关闭批次校正，避免悄悄忽略已指定的协变量。若当前比较所有样本均属同一批次水平，该常量项不可估计且不改变组间对比，因此允许继续。
- 固定 BCV 的 exactTest 只检验两组表达相同，不支持在原假设中加入 log2FC 效应阈值。若混合设计中任一比较会走固定 BCV 路径，开启该阈值检验会在运行前拒绝，避免实际检验与界面设定不一致。
- 强制选择多重复路径时两组都必须至少有两个样本；前端与 R 引擎使用相同约束。固定 BCV 必须是有限正数。
- 低表达过滤默认使用 edgeR `filterByExpr`。它是独立过滤，避免把大量没有检测能力的基因带入模型。
- DE 表中的校正 P 值 NA 在结果浏览器中单独标为“未评估”，不与通过检验但不显著的 NS 混为一类；火山图只绘制具有有效校正 P 值的基因。
- 批次是技术协变量，不是生物学分组。启用后使用 `~ batch + group`；若当前比较的设计矩阵秩亏或没有残差自由度，引擎会停止该次差异分析并说明原因。用户可检查设计或明确关闭批次校正后重跑，软件不会静默改变模型。
- 分组和批次成员必须与 counts 矩阵列名完全一致；不再把标签当正则表达式扩展匹配。一个样本不能重复分配到多个组或批次；零总计数样本在归一化前明确拒绝。
- 多组设计有至少三个可重复组时默认联合拟合共享离散度，再提取比较；固定 BCV 比较仍独立运行。意外的全局拟合失败会让运行明确失败，不会静默退回 pairwise。`DE_summary.csv` 记录每个比较实际使用的方法；各比较分别进行多重校正，不代表跨比较统一控制 FDR。
- 新的差异分析不能复用已有运行目录名，避免旧比较表或图像残留后被误认为本次结果。只重绘图形可复用原分析目录；历史中断目录单独显示为未完成状态。
- 输入矩阵中的小数会按配置取整，但取整不会把 TPM、FPKM 或已标准化表达值变成 raw counts。检测到小数/非整数值时，用户必须确认输入是适用于所选计数模型的 gene-level counts 才能进入差异设计。
- Salmon、kallisto、RSEM 等 transcript quantification 输出的 estimated counts 需要按相应工具推荐流程转换并处理转录本长度/定量不确定性；本功能的通用取整不等价于 tximport 或同类偏差校正，也不应作为该转换的替代。

## 图形与阈值

热图使用 VST 或 log-CPM；默认按行 Z-score 并对色阶截断，支持整体热图与选定基因热图独立配置图例位置（right/bottom/top/left/none）、基因簇色块位置及按分组切分列；PCA 使用同一变换后的表达矩阵并支持按分组子集绘制。整体热图的交互式样本相关矩阵及方法（Pearson/Spearman）与表达矩阵一同保存；历史运行缺少原始相关矩阵时不从缩放或 Z-score 后的热图值反推相关性。火山图使用每个比较实际运行时的 padj 与 |log2FC| 阈值，支持「自动 Top N + 额外补充自定义基因」（默认）、仅自动 Top N、仅自定义基因三种标注模式。QC、MA、MDS、样本距离、DEG 汇总和目标基因图是描述性输出，不会改变差异检验。

## 结果审计

每次差异分析都会在 `provenance/analysis_<时间>_<进程号>_<序号>/` 保存不可变配置、实际比较方法、环境信息、运行用 R 引擎源码以及源文件和清洗后矩阵的 MD5 指纹；`provenance/latest.json` 指向最近一次差异分析。后续只重绘图形不会改写该分析快照、原始 counts/样本表或正式分析日志，而是另存唯一渲染日志。新运行生成的 R 复现脚本内嵌对应引擎快照；早期运行若没有快照仍需提供匹配版本的 `rnaseq_engine.R`。

每次运行都会保存：

- `prepared/params.json`：完整输入参数；
- `logs/config_used.txt`：R 端实际使用的配置；
- `logs/sessionInfo.txt`：R 与包版本；
- `logs/run.log`：过滤、模型选择、批次可估计性和警告；
- `data/counts_clean_integer.csv` 与 `data/sample_table.csv`：清洗后的矩阵和样本设计表。

本仓库的数值对照测试使用固定随机种子的合成矩阵，逐项比较 Mynx 输出与直接调用 Bioconductor API 的 log2FC、P 值和 BH 校正 P 值；验收容差分别为 1e-8、1e-10、1e-10。覆盖项为 400 基因、两组各 3 个样本下的 DESeq2、edgeR QL、limma-voom；平衡双批次下三个引擎的加性模型；1 对 1、1 对 3 和 3 对 1 的固定 BCV edgeR exactTest；以及三组各 3 个样本时三个引擎的全部两两全局模型对比。该测试验证这些合成场景中引擎调用和结果导出与对应包 API 一致，不代表与 iDEP 数值等价，也不覆盖完全混杂批次、复杂设计、真实公开数据、独立生物学验证或所有输入分布。

本地 ORA/GSEA 每次运行另存独立结果目录，包含 `analysis.json`（实际请求参数、比较方法、输入 DE 文件 MD5、ID 映射覆盖数量、注释包版本与 R session 信息）、`terms.json` 和图表。含重复 gene ID 的 DE 文件会被拒绝，避免 GSEA 把重复输入误当成多个排名或静默剔除。在线 Enrichr 每次提交另存于 `enrichment/runs/<created_at_ms>_<task_id>/`，当前结果继续由兼容路径 `enrichment/latest.json` 读取。线上 KEGG/Enrichr 注释会随服务数据变化，参数归档不能冻结在线数据库内容。

方法学文本导出优先读取不可变分析配置和每个比较的实际运行方法；旧运行目录没有 provenance 时仍使用其历史参数回退。
Methods 汇总表按比较列出实际显著性阈值，避免把第一项比较的阈值套用到其余比较。

建议在正式报告中同时提交原始 counts、样本设计表、参数文件、运行日志和 sessionInfo，并在解释单样本比较时明确其探索性性质。

当前模型只支持分组与可选批次的加性设计，不提供受试者配对/重复测量、随机效应、任意协变量交互项或任意 contrast。若实验包含这些设计，应在支持相应模型的软件中分析，不要把 subject 直接当普通批次来替代经过验证的配对模型。

参考：

- [DESeq2 vignette](https://bioconductor.org/packages/release/bioc/vignettes/DESeq2/inst/doc/DESeq2.html)
- [edgeR User's Guide](https://bioconductor.org/packages/release/bioc/vignettes/edgeR/inst/doc/edgeRUsersGuide.pdf)
- [filterByExpr reference](https://rdrr.io/bioc/edgeR/man/filterByExpr.html)
- [ComplexHeatmap reference book](https://jokergoo.github.io/ComplexHeatmap-reference/book/)
- [nf-core/rnaseq QC overview](https://nf-co.re/rnaseq/latest/docs/usage)

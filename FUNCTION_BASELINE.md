# Mynx 功能回归基线

## 基线用途

本文档定义 Mynx 必须保护的输入、输出、文件、运行状态和测试路径。UI 重构
（Mantine 迁移、Svelte 5 + Rust 重建）只能改变展示、布局和非核心交互，
不得改变本文件中的契约。

基线生成时间为 2026-11-13。主应用当前版本为 3.0.1，源码位于仓库根目录
（Svelte 5 + Rust workspace，架构见 `docs/ARCHITECTURE.md`）。根级命令直接
运行主应用。

## 当前自动检查

| 命令 | 覆盖内容 | 当前结果 |
| --- | --- | --- |
| `npm run build` | Svelte 5 + Vite production build | 通过 |
| `npm run typecheck` | svelte-check | 通过，0 errors |
| `npm run lint` | ESLint（Svelte 5） | 通过 |
| `npm test` | vitest（前端契约、状态机、渲染 patch、golden 与竞态断言） | 通过，13 个文件/211 项（2026-11-16） |
| `npm run test:rust` | cargo test --locked（workspace：contracts/jobs/core/image/qpcr/rnaseq/charts） | 通过（2026-11-16） |
| `npm run test:r:engine` | RNA-seq R engine full DE/heatmap/plots 和 DE-only | 通过（2026-11-16） |
| `npm run resources:check` | 主应用与 Windows 安装器 R 资源同步检查 | 通过，351/351（2026-11-16） |
| `npm run charts:check` | 图表 schema、模板、链接、参考图和字段映射检查 | 通过（2026-11-16） |
| `npm run charts:verify` | 图表契约、57 个模板的 R 格式 smoke、视觉报告 | 285 次渲染通过、0 缺失；57 项需人工视觉复核（2026-11-16） |

qPCR Excel 输出与 legacy 实现逐格 golden 对比（transform/calc/best/outlier/
control-relative + 错误文案）；Excel 原生图表 XML 与 legacy 输出逐字节一致。
图片转换管线为 legacy 1:1 移植（原测试全数移植）。

## 功能不变量

### 通用

- 路由保持 `/`、`/settings`、`/qpcr`、`/rnaseq`、`/charts`、`/image` 和兼容重定向 `/tiff`
- hash 路由和 Tauri `mynx://navigate` 事件继续工作
- Tauri 无边框窗口、拖拽、最小化、最大化、关闭、置顶、原生菜单和更新能力继续工作
- 中文和英文状态由 `LanguageProvider` 管理
- 主题值保持 `system`、`graphite`、`pearl`，历史值 `dark` 和 `light` 继续归一化
- 主题、语言、置顶、图表颜色、绘图预设、图片选项、首页搜索引擎和首页高度持久化行为保持
- 用户选择的路径可包含中文、空格、方括号、非 ASCII 字符和任意允许的磁盘位置
- 取消任务后必须清理临时参数文件，已生成结果按现有服务约定保留

## qPCR 基线

### 输入

- Excel 工作簿，读取逻辑位于 `src/lib/excel-io.ts`
- qPCR 页可下载长表导入模板，含 `Target` / `Sample` / `Cq` 示例页和说明页；`Sample` 在旧工作簿路径中表示组名，重复值按行顺序配对
- 用户选择文件和工作表
- 已转换工作簿可被重新打开并自动检测基因名
- 转换阶段使用原始工作表，生成或更新 `Transformed Data`
- 计算阶段读取参考基因、目标基因、分组、重复数、计算方法、对照组、择优重复和离群值设置
- 绘图阶段支持柱状图和表达量热图，配置由 `QpcrPlotRunConfig` 定义

### 数据和算法不变量

- 转置逻辑、组块边界、缺失 Ct 标黄、参考基因识别和基因列识别保持
- 默认计算使用 `2^-(target - reference)`
- `ref-normalized` 和 `control-relative` 方法保持
- control-relative 必须要求对照组，输出方法字符串和汇总列名保持
- 择优重复和离群值剔除互斥规则保持
- 重复数、目标基因、参考基因和工作表缺失时，错误仍在执行前返回
- 保存前的参数校验顺序保持，错误不能留下半清空的工作簿

### Excel 输出

- 原文件保存回用户选择的路径
- 现有受保护工作表保留
- 生成 `Summary_All_Genes`
- 用户应用自定义组名后生成或更新 `Group Mapping`，记录原始组名与当前自定义组名；未自定义时不新增该表
- 按目标基因生成基因工作表
- 可生成 `Summary_Best_Replicates`
- 可生成 `Summary_Outlier_Removed`
- 方法、平均值、标准差、Ct 值、填补色和 `Removed` 信息保持
- `src/lib/chart-gen.ts` 继续写入 `Charts_All_Genes` 并注入原生 Excel chart XML
- 图表颜色来自 `chartColor` 配置，不由 Mantine 主题色替换

### qPCR R 绘图

- 运行器为 `src-tauri/crates/mynx-core/src/r/runner.rs` 和 `src-tauri/r/qpcr_plot_runner.R`
- 支持 PNG、SVG、PDF
- 支持柱状图、热图、误差棒、原始点、显著性统计、控制组、p 值校正、标签和热图聚类
- 支持批量模式、输出目录、统计 CSV 和安装缺失依赖入口
- Windows 非 ASCII 路径继续复制到 ASCII 临时路径后运行
- 运行中可取消，临时 JSON 和输入副本完成后清理

- 柱状图承接当前计算结果，另支持从绘图页导入 Excel/CSV 表达量汇总、下载模板和预览模板。模板预览不改动当前绘图数据。Repeat 存在时图中均值和 SD 从 Repeat 重算并在报告核对输入汇总；只有汇总值时保留柱与 SD，但样本量未知且不执行组间检验。
- 默认关闭原始点，误差棒使用均值 ± SD/SEM（表达量下限为 0）。Repeat 来源未知时默认不执行推断统计；用户确认其为独立、未配对的生物学样本后，才允许检验。推断默认在 log2(表达量) 尺度；自动所有组两两比较（至少三组且每组有效 Repeat ≥ 2）采用经典单因素 ANOVA + Tukey，双组及计划比较用 Welch t 检验。需提示经典 ANOVA + Tukey 的残差近似正态、方差齐性假设；比较对与基因级总体检验各自校正。零值阻止 log2 检验；配对/重复测量设计不受支持并需明确提示。
- 实时预览使用同一 R 绘图引擎和一个临时 PNG，可通过任务管理器取消。柱状图显著性开关与报告解耦。
- 单基因和所有基因可分别导出 PNG、PDF、SVG 或 TIFF。每次汇总表柱状图导出生成独立结果子目录，包含统计报告和可选 ZIP。

### qPCR 回归路径

1. 导入最小有效 xlsx
2. 下载 qPCR 导入模板，检查 `Raw Data` 与双语 `Instructions` 页；替换示例数据后打开模板工作簿
3. 选择工作表
4. 执行转换
5. 检查 `Transformed Data`、基因名和缺失值颜色；确认组内重复仍按输入顺序对应
6. 执行默认计算并检查 `Summary_All_Genes`
7. 执行 control-relative 并检查 control 归一化
8. 执行择优重复和离群值剔除的互斥校验
9. 保存并重新打开 xlsx
10. 生成 Excel 原生图表
11. 在 qPCR 绘图区生成 PNG、SVG、PDF
12. 取消一次正在运行的 R 绘图

- 绘图页打开模板预览，确认不改变当前数据；导入 Repeat-only CSV、summary-only XLSX 和 XLS。检查均值/SD 重算、零值 log2 检验状态、多重校正、分组名称、禁用状态和工作表切换；验证相邻组自动路径、按基因作用的自定义比较、30°/45°锚点、括号首间距/端线以及轴标题间距。通过计算页跳转后检查 Y 轴自动显示实际内参名、内参名默认斜体且可切换；直接上传表不得臆造内参名。
- 切换预览基因、拖动或用键盘移动分组、试用各比较模式和手动 Y 轴上限。隐藏 ns 或关闭括号后导出，检查报告保留完整比较、效应量、描述统计和 Methods。
- 检查四种格式和物理尺寸。批量 ZIP 内应含本次图形和报告。取消预览或导出后可重新运行，源表保持原样。
- 运行 `npm run test:qpcr:plot`：校验 log2 统计、零值阻断、比较对和总体 P 值跨基因校正、汇总值核对、summary-only 状态及 10 组压力/括号上限。

### 原始孔板分析回归

1. 从 qPCR 文件页导入包含孔位、样本、靶标、通道和 Cq 的结果表。选定通道、内参和对照组，检查 ΔΔCt 预览。对照组均值应为 1。
2. 排除中间一个重复孔，检查其后重复仍与原位置配对。撤销与重做后，检查相对表达量及预览恢复或更新。未检出值和排除孔不填补。
3. 运行质控，检查建议仍需确认。确认排除后，导出 Markdown，核对源文件、分析设置、排除孔位和已经确认的建议。
4. 导出新的 XLSX，检查 `Transformed Data` 的空位、`Summary_All_Genes`、基因工作表和 Excel 原生图表。使用现有绘图页读取结果工作簿。
5. 在 96/384 孔板通过鼠标矩形、Shift、Ctrl/Cmd、行列标签和键盘方向键选择孔位。确认 384 孔板上有数据的坐标不会因切换至 96 孔而被清除。
6. 保存并应用 JSON 模板，检查标签与角色正确恢复。核对当前实验 Cq、曲线和排除状态。
7. 用含前导说明和未知列名的结果表验证手动映射。核对预览行、通道、缺失 Cq、未命名孔的分配及 384 孔坐标。
8. 用含多个运行的 RDML 和 96/384 孔 EDS 检查运行选择与多通道 Cq、扩增曲线和熔解曲线。对加密的厂商文件，检查导出回退提示。
9. 用 Bio-Rad CFX 96/384 `.pcrd` 导入、修改样本/生物学分组/靶标/角色/排除孔并保存到副本；用 CFX Maestro 重新打开，确认 plate setup 显示编辑值且 Quantification / Gene Expression 可完成重算，无分析错误。核对扩增/熔解原始读数及复孔编号不变。受监管/用户密码文件必须显示拒绝写回提示。CFX `.pcrd` 不含已计算 Cq，Mynx ΔΔCt 仍需使用 CFX Cq 导出表。
10. 对已识别布局的 Thermo/ABI XML/JSON `.eds` 和标准 RDML 保存副本并重新导入，检查逐孔样本、靶标、任务、排除状态及原始曲线一致；RDML 多运行文件还需确认其他运行数据未被改动。对 EDS 单一内参/校准限制、未知 EDS 变体和受保护/加密条目验证明确拒绝提示。将可用样本交给对应官方软件或独立 RDML 工具重开验证，并记录仪器软件版本；在这项人工验证完成前不要把 EDS/RDML 写回描述为官方软件兼容已认证。
11. 用 LC96 `.lc96p`（RDML ZIP）和裸 RDML `.xml` 验证扩展名路由且不显示原生写回；用真实 LightCycler 480 `.ixo` 文件验证 96/384 孔位、Cq/扩增/熔解曲线。Rotor-Gene `.rex` 应有明确不支持提示，不得把管号映射成微孔坐标。用 ABI/CFX 结果表自动识别和手动列映射分别验证曲线/缺失 Cq 边界。
12. 分别从“原始厂商文件”和“厂商导出的 Excel / 结果表”两个导入框多选混合来源，确认扩展名筛选、来源标记、单文件手动列映射回退和取消状态。导入至少 4–5 块板（含一个多运行文件），切换并重排板、编辑孔位、保存/重开 Mynx 项目 JSON；确认每板曲线与编辑还原且源文件不被项目保存覆盖。将不同板上同名 Sample/Target 合并，核对按列表顺序和孔位顺序配对、修改顺序后的结果变化，以及缺失通道/对照覆盖警告。将没有 Cq 的 CFX `.pcrd` 与对应结果表一并导入：原始板可运行 QC，但不应增加空复孔或改变结果表计算值。逐板单独原生保存支持格式并验证其他板来源未被写入；旧 Excel 工作簿入口仍保持原转换和绘图流程。

## RNA-seq 基线

### 输入和导入

- CSV、TSV、XLSX、featureCounts 和 HTSeq 输入
- 支持 `counts_matrix`、`featurecounts`、`htseq`
- 基因列识别、空基因过滤、重复基因处理、计数取整和导入警告保持
- 导入后可生成缓存的规范化 CSV
- 预览分页、列名、非零计数、总基因数和警告保持

### 配置契约

`src/lib/rnaseq/types.ts` 的 `RnaSeqConfig` 必须与 `src-tauri/r/rnaseq_engine.R` 的 params.json 一一对应。

- `data_file`
- `output_dir`
- `run_name`
- `sample_labels`
- `batch`
- `overall_genes`
- `gene_clusters`
- `input`
- `groups`
- `de`
- `comparisons`
- `heatmap`
- `overall_heatmap`
- `selected_heatmaps`
- `plots`
- 运行时注入的 `steps`

### 分析和图形

- DESeq2 和 edgeR
- `filterByExpr`、`min_count`、`none`
- padj 和 log2FC 阈值
- 有重复与无重复路径，保留 BCV
- DESeq2 shrink 选项
- batch 协变量
- overall heatmap、selected heatmap、PCA、volcano 和额外 QC 图
- 结果图、DE 表、汇总表、参数、日志和清洗数据保持输出目录结构

### 输出目录

一次完整运行继续生成以下结构。

```text
<output-base>/<run-name>/
├─ DE/
│  ├─ DE_summary.csv
│  └─ DE_<comparison>.csv
├─ heatmap/
├─ plots/
├─ data/
├─ logs/
└─ prepared/
   └─ params.json
```

### 运行状态和历史

- `idle`、`running`、`done`、`failed`、`cancelled` 状态保持
- Rscript 检测、依赖检测、安装入口和日志级别保持
- Windows 非 ASCII 输出目录继续通过临时 ASCII staging 运行并复制回目标目录
- 取消后已生成文件保留，历史目录可重新加载
- `prepared/params.json` 可以恢复 UI 配置
- `DE/DE_summary.csv` 可以恢复差异结果摘要

### RNA-seq 回归路径

1. 使用 `tests/r/rnaseq-engine-test` fixture 导入 counts
2. 验证 groups、comparisons 和 batch 配置
3. 执行全步骤 `de + heatmap + plots`
4. 检查 DE summary、DE CSV、heatmap、PCA、volcano、data、logs、prepared
5. 检查中文组名在结果和 params.json 中保留
6. 执行仅 `de` 步骤并确认不生成 heatmap PNG
7. 取消一次运行并确认 R 进程树结束
8. 重新加载历史结果目录
9. 从保存的配置恢复后再次运行

## 科研绘图基线

### 模板目录

- 真实目录在 `src/lib/charts/catalog.ts`
- 当前有 57 个已验证模板
- family、id、名称、描述、icon、resource path、manifest 和 outputs 保持
- 模板 schema 由 `src/lib/charts/schema.ts` 校验
- 模板资源至少包含 manifest、sample、render.R、说明和参考图时，资源检查必须通过

### 输入和配置

- CSV、TSV、XLSX、XLS
- 字段映射和数据预览
- 模板专用参数、通用图形外观、主题、字体、图例、调色板、尺寸和 dpi
- 预设保存到 `chartStudioPresets`
- 支持模板包导入、模板资源安装、参考图加载和 ZIP 导出

### 输出和运行

- PNG、SVG、PDF、TIFF、EPS
- Rscript 检测和安装入口保持
- 运行事件包含 stage、message 和 tone
- 支持取消和错误日志
- 输出文件名沿用 `mynx-<template>.<format>` 约定
- SVG、PNG 预览和结果下载保持

### 科研绘图回归路径

1. 使用 `demoData` 和一个已验证模板生成 PNG
2. 生成 SVG、PDF、TIFF、EPS
3. 检查字段缺失提示
4. 检查 Rscript 缺失和依赖错误显示
5. 取消一次运行
6. 保存并加载一个绘图预设
7. 导入一个模板包并检查 manifest
8. 生成 ZIP 图表包
9. 抽样验证基础柱状图、火山图、PCA、热图、Venn、表格和一个高级模板

## 图片转换基线

### 输入格式

Rust `SUPPORTED_EXTENSIONS` 和前端 `IMAGE_EXTENSIONS` 必须保持同步。

```text
png, jpg, jpeg, jfif, tif, tiff, webp, bmp, gif, ico,
tga, pnm, pbm, pgm, ppm, pam, qoi, dds, svg, avif, heic, heif
```

### 选项与输出格式

- 目标输出格式：`png`（默认兼容旧配置）、`jpeg`、`webp`（无损/有损）、`avif`（纯 Rust）、`tiff`（LZW/Deflate/不压缩，保留 16-bit 与多页）、`pdf`（单图一页或多图合并）、`ico`（多尺寸）、`bmp`、`gif`、`qoi` 及 `original`（保持原格式仅压缩/编辑）
- `lossless` 和 `lossy`、PNG optimize level 1/2/3、lossy colors + Floyd–Steinberg dither、JPEG/WebP/AVIF 质量滑块
- 物理分辨率 DPI 写入（PNG `pHYs`、JPEG JFIF、TIFF Resolution、PDF 页面尺寸）与 EXIF 方向纠正/隐私剥离
- 批量几何与色彩变换：尺寸缩放（最长边/宽/高/Fit/Fill/Exact/百分比 + 不放大小图 + 插值算法）、旋转（90°/180°/270°）、水平/垂直翻转、自动去白边（Auto-trim）、灰度、反相、透明铺底
- `subfolder`、`alongside`、`custom`、保持源目录层级（`preserveTree`）及命名模板（`{name}`、`{index}`、`{width}x{height}`、`{format}`、`{date}`）
- 文字或图片水印：字体、字号、粗体、黑白或自定义十六进制颜色、透明度、旋转角度、九宫格与平铺（含间距）、背景与 logo 缩放
- 按需生成内存级前后分屏对比预览（`image_preview`，不写盘），并支持 `Ctrl+V` 剪贴板图像粘贴暂存
- 原图不被覆盖

### 事件和输出

- `started`
- 每个文件一个 `item`
- 最终 `finished`
- `taskId` 可取消
- 多页 TIFF 生成带页码的 PNG 文件
- 水印资源缺失时转换继续，`watermarkApplied` 为 false
- 结果表显示输入大小、输出大小、比例、状态、失败原因和输出目录

### 图片回归路径

1. PNG、JPEG、单页 TIFF、SVG 各转换一次
2. 多页 TIFF 验证每一页的文件名和像素尺寸
3. Unicode 路径和带空格路径各执行一次
4. 无损模式验证源文件不变
5. 有损模式验证颜色上限和输出 PNG
6. 文本水印、图片水印、缺失字体各执行一次
7. subfolder、alongside、custom 各执行一次
8. 取消批量任务并检查事件顺序
9. 打开输出目录并重新加载结果表

## 主题、语言和原生能力基线

### 主题

- 启动时读取保存的 `theme`
- `system` 跟随系统 light/dark
- `graphite` 和 `pearl` 可直接切换
- 设置页切换后当前页面立即更新
- 重启后主题仍保留

### 语言

- 启动语言保持当前行为
- `zh` 和 `en` 切换后页面标题、导航、按钮、字段、教程、toast 和状态同步
- 原生菜单语言事件继续触发
- 长中文和英文不遮挡主操作

### Tauri 和更新

- 无边框窗口控制正常
- 置顶状态同步 TitleBar、Settings 和原生菜单
- 文件拖放会更新 fs scope
- `assetProtocol` 可加载结果图片和模板参考图
- 更新提示、下载、重试、稍后和重启行为保持

## 回归记录模板

每次迁移提交至少记录以下信息。

```text
Mynx version:
Commit:
OS:
Node/npm:
React:
Tauri:
R/Rscript:
Rust:
Fixture SHA-256:

npm run build: PASS/FAIL
npm run lint: PASS/FAIL
npm test: PASS/FAIL
npm run test:rust: PASS/FAIL
npm run test:r:engine: PASS/FAIL

qPCR numerical diff:
RNA-seq output diff:
Chart output diff:
Image output diff:
Theme/light-dark result:
zh/en result:
Cancel result:
Historical load result:
```

## 迁移期间禁止通过 UI 改变的内容

- R 脚本算法、统计方法和参数默认值
- Rust 图像编解码、压缩、水印、页码命名和输出策略
- Excel 工作表、列名、填补色、计算结果和 chart XML
- RNA-seq params.json 字段、输出目录、DE 文件、热图文件和日志文件
- 图表模板 manifest、sample、render.R、参考图和输出格式
- Tauri capability、fs scope、shell allowlist、菜单事件和 updater endpoint

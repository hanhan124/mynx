# COMPATIBILITY_MATRIX — Mynx 3.x 兼容性

> 旧应用（React/Mantine，仓库根目录 src/ + src-tauri/）保留为 legacy reference。
> 本矩阵记录新应用对既有行为、文件与用户数据的兼容策略。

## 配置与持久化

| Legacy | New | 状态 |
| --- | --- | --- |
| config.json store key `theme`（system/graphite/pearl；dark/light 归一化） | SQLite settings.theme（同枚举；normalize 逻辑一致） | 兼容（Rust 启动迁移 config.json） |
| `alwaysOnTop` | SQLite settings.alwaysOnTop | 兼容 |
| `chartColor`（#RRGGBB[AA]，非法回退 #3C9FDF） | SQLite settings.chartColor（同一校验） | 兼容 |
| `chartStudioPresets`（JSON 数组） | SQLite settings.chartStudioPresets | 兼容 |
| `imageConverterOptions`（JSON blob） | SQLite settings.imageConverterOptions | 兼容 |
| localStorage `mynx-language` / `mynx-search-engine` / `mynx-home-header-height` | settings.language / searchEngine / homeHeaderHeight（settings_migrate_legacy 幂等合并） | 兼容 |
| localStorage `mynx-theme` | 不再使用（SQLite 为主；迁移读取） | 兼容 |

## 路由与窗口

| Legacy | New | 状态 |
| --- | --- | --- |
| HashRouter 路由 `/` `/settings` `/qpcr` `/rnaseq` `/charts` `/image`，`/tiff`→`/image` | 同（自研 hash 路由） | 兼容 |
| `/ui-showcase`（Mantine showcase） | 移除（新组件体系无此页） | 有意退役 |
| 菜单事件 mynx://navigate / toggle-language / help / about / always-on-top | 同名同 payload | 兼容 |
| 无边框窗口、拖拽、最小化/最大化/关闭、置顶 | 同 | 兼容 |
| 拖放 fs scope 补授权（unstable 特性 WebviewEvent 路径） | 同 | 兼容 |
| capability / fs scope / shell allowlist | 逐字保留 legacy default.json | 兼容 |
| updater endpoint + pubkey | 同 | 兼容 |
| 资源 r/ 打包 | 同（src-tauri/r/，57 模板 + 引擎脚本） | 兼容 |

## qPCR

| Legacy | New | 状态 |
| --- | --- | --- |
| transformQpcrData 输出（Transformed Data、黄色填补、冻结窗格、列宽） | Rust math + WorkbookPatch → ExcelJS 哑渲染 worker | golden fixture 逐格对比 |
| calculateQpcr（Summary_All_Genes / 基因表 / Best-Replicates / Outlier-Removed / 方法标注） | 同 | golden fixture 逐格对比 |
| PROTECTED_SHEETS 行为、非保护表删除 | 同（worker 侧展开 __NON_PROTECTED__） | 兼容 |
| Excel 原生图表（chart XML 注入、chartColor 颜色、errBars） | Rust zip + XML 移植（chart-xml.ts 1:1） | 输出 XML 对比 |
| qpcr_plot_runner.R 参数（QpcrPlotRunConfig ~60 字段） | 同一 JSON（Rust 类型生成 TS 绑定） | 兼容 |
| 汇总表柱状图 | 当前计算结果或 Excel/CSV 汇总表可直接预览、导出四种格式及统计 XLSX；Repeat 是计算/绘图/检验的观测来源，误差棒为均值 ± SD/SEM（在 0 截断），原始点默认关闭；用户确认 Repeat 为相互独立、未配对的生物学样本后才执行推断统计。统计默认在 log2 尺度；自动所有组两两或相邻组比较（至少三组且每组有效 Repeat ≥ 2）使用单因素 ANOVA + Tukey，双组及计划比较使用 Welch t 检验；自定义比较支持全基因或指定基因；比较对与基因级总体检验分别校正 P 值 | 旧参数和批处理路径继续可用，增强柱图结果按本次导出独立保存；新统计参数通过 barOptions 扩展 |
| Rscript 检测 / 依赖安装入口 / 取消 / ASCII 输入副本 | Rust 运行器（行为逐行对齐） | 兼容 |
| Bio-Rad CFX `.pcrd` 原始数据与孔板修改 | 读取标准加密容器；写回样本名、生物学分组、靶标、角色、对照组/内参标记和排除状态；同步靶标分析集合，保留原复孔编号及原始 `runData`，回读校验后原子写回/另存 | CFX Maestro 重开并成功重算验证；受监管/用户密码保护文件拒绝写回 |
| CFX `.pcrd` 计算 Cq | 原生文件只含原始读数与分析参数，未持久化软件计算的 Cq；Mynx 需导入 CFX Cq 导出表计算 ΔΔCt | 不以近似曲线阈值冒充仪器 Cq |
| Thermo/ABI `.eds` 与 RDML 原生写回 | 仅对检测到的 Thermo/ABI EDS XML (`apldbio/sds/plate_setup.xml`)、QuantStudio EDS JSON (`setup/plate_setup.json`) 和标准 RDML 开放原生保存；写回样本/靶标/任务/排除状态及格式支持的 ΔΔCt 设置，保留原始曲线条目；先写同目录临时副本并重新导入校验，再原子保存。未知 EDS 布局、加密/不支持的 ZIP 条目和无法由格式表达的多内参/多校准组合拒绝写回。RDML 修改共享样本/靶标定义前会检查其他运行引用，避免跨运行静默改动 | Rust 级往返导入校验已实现；尚未用 Thermo/ABI 官方软件或多种 RDML 消费端完成人工重开验证，因此现阶段作为有明确格式限制的实验性保存；未识别的原始格式只读，可导出 Mynx JSON 模板或标准结果表 |
| Roche `.ixo` / `.lc96p` 与 RDML 裸 XML | `.ixo` 通过 OpenReadout 导入；`.lc96p` 按 RDML 读取；裸 `.xml` 仅在根元素为 RDML 时接受。它们当前可读和进行曲线/QC 检查，但不会显示原生写回入口；`.ixo` 运行仍须为 96/384 微孔板 | `.lc96p` 与裸 RDML XML 路由由集成测试覆盖；`.ixo` 格式由锁定的 OpenReadout reader 实现，需用真实 96/384 文件验证孔位/曲线 |
| Qiagen Rotor-Gene `.rex` | 暂不进入 RunDocument 编辑器：Rotor-Gene 以转子管号和单列几何描述样本，当前板图契约只允许 96/384 微孔板。可先从仪器导出结果表并手动映射 | 扩展 RunDocument 到转子布局前，不做原始文件读写或伪造 A01 坐标 |
| 多板实验项目 | `QpcrExperimentDocument` 保留有序板列表与每板独立来源；原始仪器文件和厂商导出表分框多选导入，文件内多个运行各自成为板。无所选 Cq 通道的原始板继续用于曲线/QC，不进入 ΔΔCt；其余跨板相同 Sample/Target 名会合并，观测按板列表顺序、再按板内孔位顺序配对；不同生物学样本必须用不同 Sample 名。JSON 项目可恢复全部 Mynx 编辑与读数；原生写回仍逐板、逐来源文件进行 | 单板算法黄金行为保持；新增跨板聚合、无 Cq 板跳过和空板列表验证。回归需覆盖 4–5 板、排序、同名汇总、项目往返及各板分别写回 |

## RNA-seq

| Legacy | New | 状态 |
| --- | --- | --- |
| RnaSeqConfig（params.json，snake_case） | Rust RnaSeqConfig + serde defaults（同字段同默认值） | 兼容（ts-rs 生成 TS） |
| groups/batch/gene_clusters 键序 | serde_json preserve_order | 兼容 |
| counts 导入（csv/tsv/xlsx/featureCounts/htseq、重复基因、取整） | mynx-rnaseq 移植（matrix.ts 1:1） | 冒烟断言移植为 Rust 测试 |
| rnaseq_engine.R 调用（steps 参数、params.json、输出目录结构） | Rust 运行器（同一脚本、同一参数） | 兼容 |
| Windows 非 ASCII 输出 ASCII 暂存 | 同 | 兼容 |
| prepared/params.json 恢复、DE_summary 恢复、历史目录扫描 | mynx-rnaseq results 移植 | 兼容 |
| 取消 → 进程树终止、已生成文件保留 | 同 | 兼容 |

## 科研绘图

| Legacy | New | 状态 |
| --- | --- | --- |
| 57 模板目录/manifest/sample/render.R/参考图 | 同资源（src-tauri/r/chart-templates） | 兼容 |
| chart_runner.R / chart_runtime.R（chart_event JSON 行） | 同脚本；Rust 解析事件行 | 兼容 |
| Windows 内置模板目录传给 R | 可等价转换的盘符扩展路径在写入 `templateDir` 时转为普通盘符路径 | 兼容 |
| 输出命名 mynx-<template>.<format>、sidecar JSON | 同 | 兼容 |
| 预设 chartStudioPresets | SQLite 同键迁移 | 兼容 |
| ZIP 图表包 / 模板包导出导入 | Rust zip crate | 格式一致 |

## 图片转换

| Legacy | New | 状态 |
| --- | --- | --- |
| Rust 管线（编解码、压缩、水印、多页 TIFF、EXIF、SVG 栅格化） | mynx-image 扩展支持 PNG/JPEG/WebP/AVIF/TIFF/PDF/ICO/BMP/GIF/QOI 互转、系统原生 HEIC/HEIF 解码、DPI 写入、几何/色彩变换、斜向自定义色水印与内存级分屏预览；未指定 `outputFormat` 时默认 PNG | 兼容（旧 `imageConverterOptions` 100% 向后兼容） |
| ConvertEvent 结构 | 同（contracts 同型） | 兼容 |
| SUPPORTED_EXTENSIONS | 原 19 种格式 + `avif`/`heic`/`heif`（前后端同步锁定） | 兼容扩展 |
| 输出目录策略 subfolder/alongside/custom、重名变体 | 同，并可选保持子目录层级与文件名模板 | 兼容扩展 |

## 退役项

- React 18 / Mantine 8 / React Router / 旧 AppShell / 旧 CSS（legacy 树保留但不再使用）
- tauri-plugin-store（新应用不注册；Rust 直读旧 config.json 迁移后该文件不再写入）
- localStorage 作为核心业务存储（仅非核心缓存）
- `/ui-showcase`、天气组件保留但数据面切换到 weather_by_ip（契约不变）

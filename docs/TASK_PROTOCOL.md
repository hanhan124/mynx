# TASK_PROTOCOL — Mynx 3.x 任务与事件协议

> 所有任务事件、日志、错误与结果文档带 `v`（= 1）版本字段。
> 契约来源：`src-tauri/crates/mynx-contracts`；TS 绑定由 ts-rs 生成。

## 任务状态机

```
queued ──▶ running ──▶ succeeded
   │          │    ├──▶ failed
   │          │    └──▶ cancelled
   └──────────┴───（cancel 请求：协作 token + 硬杀钩子）
```

- `TaskRecord { v, id, kind, label, status, createdAtMs, startedAtMs?,
  finishedAtMs?, progress?, detail?, error?, outputDir? }`
- `TaskKind`: imageConvert | qpcrPlot | qpcrExcel | rnaseqRun | chartRun |
  rInstall | rDependencyCheck
- 任务中心快照：`invoke("tasks_list")`；实时更新：事件 `mynx://task-changed`。
- 取消：`invoke("tasks_cancel", { id })` → JobManager 触发该任务的
  取消 token 与硬杀钩子（R 进程树 `taskkill /PID x /T /F`）。

## 命令面（摘要）

### 通用
| 命令 | 参数 → 返回 |
| --- | --- |
| settings_load / settings_save | () → SettingsDoc / (doc) → () |
| settings_migrate_legacy | (LegacySettings) → ()（幂等） |
| tasks_list / tasks_cancel | () → TaskRecord[] / (id) → bool |
| app_info | () → { version, exePath, isPortable } |
| open_path | (path) → bool（资源管理器打开输出目录） |
| resource_r_path | (script) → string（resourceDir()/r/…） |
| cleanup_update_bak | () → () |

### R 运行时
| 命令 | 说明 |
| --- | --- |
| r_status | Rscript 发现状态（缓存） |
| r_check_dependencies | 包安装检测（不加载包） |
| r_install_runtime | winget/brew 安装 R（任务；日志事件 mynx://r-install-log） |
| r_install_packages | CRAN + Bioconductor 安装（任务；Channel + 事件） |

### 图片转换
| 命令 | 说明 |
| --- | --- |
| image_collect_files | 文件/文件夹展开为支持格式列表 |
| image_convert_start | 启动批量转换；进度走 Channel<ConvertEvent>；返回 job id |
| image_convert_cancel | 取消（= tasks_cancel） |
| image_thumbnail | 缩略图（base64 PNG data URL） |

ConvertEvent（tag = kind，字段 camelCase，与 legacy 逐字节兼容）：
`started { total }` → 每文件 `item { index, total, source, status, outputs,
error?, originalBytes, outputBytes }` → `finished { status: completed|cancelled,
ok, failed, totalInput, totalOutput, watermarkApplied }`。

### qPCR
| 命令 | 说明 |
| --- | --- |
| qpcr_transform | SheetSnapshot → TransformResult（WorkbookPatch + 基因/组名） |
| qpcr_calculate | CalcRequest → CalcResult（Summary/基因表 patch + chart_series） |
| qpcr_calculate_run | RunDocument + 通道、内参、对照组 → RunCalculation（新工作簿用 patch + chart_series） |
| qpcr_parse_run_file | 用户选取的本地路径和运行索引 → RunDocument |
| qpcr_preview_run_table / qpcr_import_mapped_table | 表格与工作表 → RunTablePreview；表格和手动列映射 → RunDocument |
| qpcr_resize_plate / qpcr_apply_plate_template | 切换 96/384 孔板、应用带版本号的 JSON 板图模板 |
| qpcr_plot_import | Excel/CSV 路径及可选工作表 → PlotExpressionData。Rust 解析行、保留标识并补算缺失汇总值 |
| qpcr_plot_from_summary | 当前计算产生的 Summary_All_Genes SheetPatch → PlotExpressionData |
| qpcr_plot_run | QpcrPlotRunConfig → QpcrPlotRunResult；日志 Channel<LogLine>；任务化可取消；错误哨兵 QPCR_PLOT_CANCELLED；实时预览返回 PNG 数据 URL，正式柱状图导出返回本次结果目录、文件及报告路径 |

qPCR Excel 流程：前端 ExcelJS 兼容 worker 提取 SheetSnapshot（值 + 黄色填补
标记）→ Rust 计算返回 WorkbookPatch → worker 哑渲染写回并保存。数学与输出
结构 100% 来自 Rust（golden fixture 对比锁定行为）。
汇总表柱状图中 Repeat 是观测来源；含 Repeat 时以其重算柱高和均值 ± SD/SEM 误差棒（在表达量下限 0 截断），导出报告核对输入 Average/Stdev。用户确认 Repeat 是相互独立且未配对的生物学样本后才执行推断统计；来源未知时只绘图和描述统计。统计默认在 log2 表达量尺度；自动的所有组两两比较在至少三组且每组均有至少两个有效 Repeat 时使用经典单因素 ANOVA + Tukey HSD，两组及计划比较使用 Welch t 检验。经典 ANOVA + Tukey 需近似正态残差和方差齐性，软件不自动检查。比较对与基因级总体检验分别校正 P 值。总体检验任一组有效 Repeat 少于 2 个时不执行并说明原因。Summary-only 没有样本量，不能组间检验；log2 模式遇到零值将标记为不可检验。当前统计按独立组处理，不支持配对/重复测量。改变统计实现时执行 `npm run test:qpcr:plot`，并同步 `installer/src-tauri/resources/r/qpcr_plot_runner.R`。
自定义组名由 worker 写回 `Transformed Data`；同时创建或更新 `Group Mapping`
工作表记录原始组名与当前自定义组名，不改变计算读取的 `Transformed Data` 列结构。

原始孔板分析按板序保留样本内各靶标的重复位置，只计算靶标和内参 Cq 齐全的配对。排除和未检出保留为空位，报告记录选定通道、内参、对照组及确认的 QC 排除。ExcelJS worker 将 Rust 的 patch 渲染到新建工作簿。
原始文件和结果表导入注册到 JobManager，启动时通过 Channel 返回任务 ID。外部格式解析器返回后会检查取消令牌，再决定是否发布结果。板图模板仅保存样本、靶标、角色和参考标记，当前实验的测量值与排除决定独立保留。

#### 仪器格式回归样本

将公开文件保存到同一目录，使用下表中的本地文件名。测试读取仪器记录并验证板型、曲线、运行切换和加密格式回退。

| 本地文件名 | 样本 |
| --- | --- |
| `BioRad_qPCR_melt.rdml` | [Bio-Rad 扩增与熔解 RDML](https://github.com/kablag/RDML/blob/a898512fd9429d8ff9ab09a105b102ee45e1c554/inst/extdata/BioRad_qPCR_melt.rdml) |
| `7500-real.eds` | [ABI 7500 EDS](https://github.com/kablag/RDML/blob/a898512fd9429d8ff9ab09a105b102ee45e1c554/inst/extdata/from_abi7500/sce.eds) |
| `qs5-real.eds` | [QuantStudio 5 EDS](https://github.com/cgevans/qslib/blob/962bd2295b29ab7ba3a869f8261509bf1c8be3c1/tests/test.eds) |
| `qs-v2-fixture.eds` | [QuantStudio v2 EDS](https://github.com/cgevans/qslib/blob/962bd2295b29ab7ba3a869f8261509bf1c8be3c1/tests/v2_test.eds) |
| `cfx-encrypted-real.pcrd` | [Bio-Rad 加密 PCRD](https://github.com/RByers/zpcrweb/blob/main/samples/20260720_Luna_noRT.pcrd) |

```powershell
$env:MYNX_QPCR_FIXTURES = 'C:\path\to\qpcr-fixtures'
cargo test --locked --manifest-path src-tauri/Cargo.toml -p mynx-qpcr --test run_import -- --include-ignored
```

### RNA-seq
| 命令 | 说明 |
| --- | --- |
| rnaseq_default_config | 默认 RnaSeqConfig（Rust 单一来源） |
| rnaseq_merge_config | deepMerge 历史 params.json 到默认配置 |
| rnaseq_import_counts | counts 导入（csv/tsv/xlsx/featureCounts/htseq） |
| rnaseq_run | 启动 rnaseq_engine.R；Channel<LogLine>；Windows 非 ASCII 输出目录 ASCII 暂存 |
| rnaseq_cancel / rnaseq_list_runs / rnaseq_load_params / rnaseq_read_de_summary / rnaseq_list_result_files | 历史/结果目录操作 |

### 科研绘图
| 命令 | 说明 |
| --- | --- |
| charts_import_data | CSV/TSV/XLSX → ChartImportedData（列 + 行预览） |
| charts_run | ChartRunConfig → ChartRunResult；chart_event JSON 行解析为 ChartRunEvent（stage/level/message/progress）；任务化可取消 |
| charts_read_manifest | 读 r/chart-templates/<id>/manifest.json |
| charts_export_zip | 图表包/模板包 ZIP 导出 |
| charts_install_template_package | 模板包导入安装 |

## 日志协议

`LogLine { v, tsMs, level: info|warning|error|success, message }` 经 Tauri
Channel 流式发送。R 输出行分类与 legacy 一致：
`^Error|Error in|Execution halted|[ERROR]` → error；`^Warning|[WARN]` →
warning；`[OK]|[DONE]` → success；其余 info。

## 错误协议

命令错误统一序列化为 `MynxError { v, code, message }`（code: io | validation |
notFound | cancelled | process | internal）。前端 `tauri.ts` 把拒绝的调用映射
为 CommandError，`localizeErrorMessage` 按语言映射错误文案（legacy 行为）。

## 取消语义（不变量）

- 取消必须触达真实进程：R → 进程树终止；图片转换 → 管线标志位。
- 取消后已生成文件保留；临时 params/输入副本清理。
- RNA-seq：status → cancelled，`已取消(退出码 N);已生成的文件保留在输出目录`。
- qPCR 绘图：error = QPCR_PLOT_CANCELLED 哨兵（前端据此显示取消状态）。
- 图片转换：finished.status = cancelled。

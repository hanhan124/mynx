import type { RunDocument } from "../../lib/contracts/generated/qpcr_run/RunDocument.js";

export function qpcrAnalysisTemplate(language: "zh" | "en"): string {
  if (language === "zh") {
    return `# qPCR 实验与分析记录（MIQE 参考模板）

> 请按实验实际填写；Mynx 不会自动推断未提供的实验信息。本模板用于记录，不替代实验设计审查。

## 1. 实验概况
- 项目/实验名称：
- 实验日期：
- 操作者：
- 仪器型号与软件版本：
- 原始数据文件/工作表：
- 样本与分组说明：

## 2. 样本与实验设计
- 生物学重复数及其定义：
- 技术重复数：
- 样本处理、核酸提取方法：
- RNA/DNA 质量与定量方法：
- 反转录试剂、输入量及反应条件（如适用）：

## 3. 引物与检测体系
- 靶标/基因及引物序列（5′→3′）：
- 扩增子长度：
- 检测化学/探针信息：
- 扩增效率与标准曲线范围：
- 特异性验证（熔解曲线/电泳/测序）：
- 参考基因及稳定性依据：

## 4. 对照与质量控制
- 无模板对照（NTC）：
- 无反转录对照（如适用）：
- 阳性/阴性对照：
- 排除标准及排除样本/孔：
- 缺失 Ct 与黄色填补值的检查及处理说明：
- 偏差、异常曲线或重复间差异：

## 5. Mynx 分析设置
- Mynx 版本：
- 参考基因：
- 分析方法（2^-ΔCt / 2^-ΔΔCt）：
- 对照组：
- 重复数/最佳重复设置：
- 离群值设置：
- 转换表中的黄色填补单元格数：
- 运行日期与输出文件：

## 6. 结果与报告
- 归一化与统计方法：
- 多重检验校正方法（如适用）：
- 主要结果/图表文件：
- 统计结果文件：
- 结果解释与限制：
- 原始数据、分析文件及版本保存位置：
`;
  }

  return `# qPCR experiment and analysis record (MIQE reference template)

> Complete this from the experiment. Mynx does not infer information that was not provided. This record supports reporting; it does not replace experimental-design review.

## 1. Experiment overview
- Project / experiment:
- Date:
- Operator:
- Instrument model and software version:
- Raw data file / worksheet:
- Sample and group description:

## 2. Samples and design
- Number and definition of biological replicates:
- Number of technical replicates:
- Sample treatment and nucleic-acid extraction:
- RNA/DNA quality and quantification:
- Reverse-transcription reagents, input, and conditions (if applicable):

## 3. Primers and assay
- Target and primer sequences (5′→3′):
- Amplicon length:
- Detection chemistry / probe details:
- Amplification efficiency and standard-curve range:
- Specificity validation (melt curve / gel / sequencing):
- Reference gene and stability rationale:

## 4. Controls and quality control
- No-template control (NTC):
- No-RT control (if applicable):
- Positive / negative controls:
- Exclusion criteria and excluded samples/wells:
- Review and handling of missing Ct and yellow imputed values:
- Deviations, abnormal curves, or replicate variation:

## 5. Mynx analysis settings
- Mynx version:
- Reference gene:
- Analysis method (2^-ΔCt / 2^-ΔΔCt):
- Control group:
- Replicate / best-replicate setting:
- Outlier setting:
- Yellow imputed cells in transformed data:
- Run date and output files:

## 6. Results and reporting
- Normalization and statistical methods:
- Multiple-testing correction (if applicable):
- Main results / figure files:
- Statistics file:
- Interpretation and limitations:
- Location of archived raw data, analysis file, and version:
`;
}
export function qpcrRunAnalysisRecord(
  language: "zh" | "en",
  run: {
    document?: RunDocument;
    documents?: RunDocument[];
    experiment?: { name: string };
    channel: string;
    referenceChannel: string;
    referenceGene: string;
    controlGroup: string;
  },
  calculatedAt: string,
  outputFile: string,
): string {
  const { channel, referenceChannel, referenceGene, controlGroup } = run;
  const documents = run.documents?.length ? run.documents : run.document ? [run.document] : [];
  const zh = language === "zh";
  const plateLabel = (document: RunDocument) =>
    [document.metadata.sourceFile, document.metadata.runNames?.[document.metadata.runIndex ?? 0]]
      .filter(Boolean).join(" / ");
  const excludedWells = documents.flatMap((document) =>
    Object.entries(document.assignments.wells)
      .filter(([, assignment]) => assignment?.excluded)
      .map(([position]) => `${plateLabel(document)} · ${position}`),
  );
  const qcReports = documents.flatMap((document) => document.qcReport ? [{ document, report: document.qcReport }] : []);
  const confirmed = qcReports.flatMap(({ document, report }) => report.findings
    .filter((finding) => finding.userConfirmed && finding.wells.some((well) => {
      const position = `${String.fromCharCode(65 + well.row)}${String(well.column + 1).padStart(2, "0")}`;
      return document.assignments.wells[position]?.excluded;
    }))
    .map((finding) => ({ ...finding, source: plateLabel(document) })));
  const pending = qcReports.flatMap(({ document, report }) => report.findings
    .filter((finding) => !finding.userConfirmed)
    .map((finding) => ({ ...finding, source: plateLabel(document) })));
  const fields = [
    [
      zh ? "仪器型号与软件版本" : "Instrument model and software version",
      [...new Set(documents.map((document) => [document.metadata.instrument, document.metadata.softwareVersion]
        .filter(Boolean).join(" / ")).filter(Boolean))].join("; "),
    ],
    [zh ? "原始数据文件/工作表" : "Raw data file / worksheet",
      run.experiment?.name ? `${run.experiment.name}\n${documents.map(plateLabel).join("\n")}` : documents.map(plateLabel).join("\n")],
    [zh ? "参考基因" : "Reference gene", referenceGene],
    [zh ? "分析方法（2^-ΔCt / 2^-ΔΔCt）" : "Analysis method (2^-ΔCt / 2^-ΔΔCt)", "2^-ΔΔCt"],
    [zh ? "对照组" : "Control group", controlGroup],
    [
      zh ? "排除标准及排除样本/孔" : "Exclusion criteria and excluded samples/wells",
      excludedWells.join(", ") || (zh ? "无" : "None"),
    ],
    [
      zh ? "运行日期与输出文件" : "Run date and output files",
      [calculatedAt, outputFile].filter(Boolean).join(" · "),
    ],
    [
      zh ? "归一化与统计方法" : "Normalization and statistical methods",
      run.experiment
        ? zh
          ? "按样本与靶标在实验板列表顺序、每板孔位顺序配对。每个完整配对先计算 2^-ΔCt，再除以该靶标在对照组内的平均值。排除和未检出的孔保留原位置，缺失配对不参与均值和标准差。"
          : "Target and reference wells are paired by experiment plate order, then by well order within each plate. Each complete pair's 2^-ΔCt is divided by the calibrator mean for that target. Excluded and undetermined wells retain their slots. Incomplete pairs do not contribute to the mean or standard deviation."
        : zh
          ? "按样本与靶标在板上出现的顺序配对。每个完整配对先计算 2^-ΔCt，再除以该靶标在对照组内的平均值。排除和未检出的孔保留原位置，缺失配对不参与均值和标准差。"
          : "Target and reference wells are paired in plate order within each sample. Each complete pair's 2^-ΔCt is divided by the calibrator mean for that target. Excluded and undetermined wells retain their slots. Incomplete pairs do not contribute to the mean or standard deviation.",
    ],
  ];
  let record = qpcrAnalysisTemplate(language);
  const separator = zh ? "：" : ":";
  for (const [label, value] of fields) {
    const line = `- ${label}${separator}`;
    record = record.replace(line, () => `${line} ${value}`);
  }
  const qcTitle = zh ? "质控诊断" : "QC diagnostics";
  const confirmedTitle = zh ? "已确认的排除建议" : "Confirmed QC exclusions";
  const openTitle = zh ? "其他诊断" : "Other QC findings";
  const channelLabel = zh ? "分析通道" : "Analysis channel";
  const referenceLabel = zh ? "内参通道" : "Reference channel";
  const formatFinding = (finding: (typeof confirmed)[number]) =>
    `- ${finding.source} · ${zh ? finding.message : (finding.messageEn ?? finding.message)} (${JSON.stringify(finding.details)})`;
  const settings = qcReports.map(({ document, report }) => report.config
    ? `- ${plateLabel(document)}${separator} ${JSON.stringify(report.config)} (${report.timestamp})\n` : "").join("");
  const recommendations = [...new Set(qcReports.map(({ report }) => report.summary.referenceGeneRecommendation).filter(Boolean))];
  const referenceNote = recommendations.length
    ? `- ${zh ? "内参稳定性建议" : "Reference stability recommendation"}${separator} ${recommendations.join("; ")}\n`
    : "";
  return [
    `${record}\n## ${qcTitle}\n\n- ${channelLabel}${separator} ${channel}\n- ${referenceLabel}${separator} ${referenceChannel}\n${settings}${referenceNote}`,
    confirmed.length ? `\n### ${confirmedTitle}\n\n${confirmed.map(formatFinding).join("\n")}\n` : "",
    pending.length ? `\n### ${openTitle}\n\n${pending.map(formatFinding).join("\n")}\n` : "",
  ].join("");
}

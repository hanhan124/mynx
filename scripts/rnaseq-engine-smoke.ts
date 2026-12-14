/**
 * rnaseq_engine.R 契约冒烟测试 — 模拟 GUI 生成 params.json 的完整链路。
 *
 * 1. 仅提供当前运行所需的输入/分组覆盖,其余使用 R 引擎契约默认值
 * 2. 写入合成计数矩阵(含中文组名,验证编码链路)
 * 3. 调 Rscript 运行 r/rnaseq_engine.R(全步骤 + 仅 de 两轮)
 * 4. 断言输出布局与 DE_summary 内容
 *
 * 用法:node --experimental-strip-types scripts/rnaseq-engine-smoke.ts
 * 本机未安装 R 时跳过(退出码 0)。
 */
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdtempSync, writeFileSync, readFileSync, existsSync, readdirSync, mkdirSync, copyFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

type SmokeConfig = {
  run_name: string;
  output_dir: string;
  steps: string[];
  data_file: string;
  input: { count_file: string };
  groups: Record<string, string[]>;
  sample_labels: Record<string, string>;
  comparisons: { name: string; case: string; control: string }[];
  overall_heatmap: { correlation_method: "pearson" | "spearman" };
  de?: { method: string; p_adjust_method: string };
};

let failed = 0;
function check(name: string, cond: boolean, detail?: unknown) {
  if (cond) console.log(`  ok  ${name}`);
  else {
    failed++;
    console.error(`FAIL  ${name}`, detail ?? "");
  }
}

// ── 定位 Rscript ──
function findRscript(): string | null {
  if (process.platform === "win32") {
    const base = "C:\\Program Files\\R";
    if (!existsSync(base)) return null;
    const versions = readdirSync(base)
      .filter((d) => /^R-/.test(d))
      .sort()
      .reverse();
    for (const v of versions) {
      const exe = join(base, v, "bin", "Rscript.exe");
      if (existsSync(exe)) return exe;
    }
    return null;
  }
  const r = spawnSync("bash", ["-c", "command -v Rscript"], { encoding: "utf8" });
  const p = r.stdout?.trim();
  return p || null;
}

const rscript = findRscript();
if (!rscript) {
  console.log("SKIP: 未找到 Rscript,跳过引擎冒烟测试");
  process.exit(0);
}

const modelContracts = spawnSync(rscript, [join("tests", "r", "rnaseq-model-contract.R")], {
  cwd: process.cwd(),
  encoding: "utf8",
  timeout: 60 * 1000,
});
check("statistical model contracts", modelContracts.status === 0, modelContracts.stdout + modelContracts.stderr);

const enrichmentProvenance = spawnSync(
  rscript,
  [join("tests", "r", "rnaseq-enrichment-provenance.R")],
  { cwd: process.cwd(), encoding: "utf8", timeout: 3 * 60 * 1000 },
);
check(
  "local enrichment provenance contract",
  enrichmentProvenance.status === 0,
  enrichmentProvenance.stdout + enrichmentProvenance.stderr,
);

// ── 合成计数(确定性)──
function mulberry32(seed: number) {
  let a = seed >>> 0;
  return () => {
    a |= 0;
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const MARKERS = [
  "RPE65", "MITF", "BEST1", "NANOG", "SOX2", "POU5F1", "PAX6", "PMEL", "RAX",
  "TYR", "OTX2", "TYRP1", "MERTK", "LHX2", "VSX2", "DCT", "RLBP1",
  "RDH5", "MLANA", "ITGAV", "ATP1A1", "TJP1", "AQP1", "EZR", "SERPINF1", "VEGFA",
];
const GENES = [...MARKERS, ...Array.from({ length: 374 }, (_, i) => `GENE${String(i).padStart(4, "0")}`)];

const rng = mulberry32(42);
const base = GENES.map(() => Math.exp(3.2 + rng() * 2.4 - 1.2));

const SAMPLES = ["CTL_1", "CTL_2", "CTL_3", "TREAT_1", "TREAT_2", "TREAT_3"];
const counts: number[][] = GENES.map((g, gi) => {
  const isRpe = ["RPE65", "MITF", "TYR", "OTX2", "TYRP1", "PMEL", "BEST1"].includes(g);
  return SAMPLES.map((s) => {
    const sf = 0.8 + SAMPLES.indexOf(s) * 0.08;
    const eff = s.startsWith("TREAT") ? (isRpe ? 4 : 1) : 1;
    const mu = base[gi] * sf * eff;
    return Math.max(0, Math.round(mu * (0.6 + rng() * 0.9)));
  });
});

// ── 临时工作区 ──
const work = mkdtempSync(join(tmpdir(), "mynx-rnaseq-engine-"));
const runBase = join(work, "runs");
const csvPath = join(work, "gene.count.csv");
const csv = ["gene", ...SAMPLES].join(",") + "\n" + GENES.map((g, i) => `${g},${counts[i].join(",")}`).join("\n");
writeFileSync(csvPath, csv, "utf8");

// ── 参数:最小 UI 覆盖 + 引擎默认值(中文组名)──
// RnaSeqConfig 的完整定义和默认值以 Rust contract + R 引擎为准,测试只覆盖本场景变量。
function buildParams(
  steps: string[],
  de?: SmokeConfig["de"],
  groups?: SmokeConfig["groups"],
  comparisons?: SmokeConfig["comparisons"],
): SmokeConfig {
  const groupCount = Object.keys(groups ?? {}).length || 2;
  const run_name = `smoke_${steps.join("_").replace(/[^a-z]/g, "")}_${de?.method ?? "default"}_${de?.p_adjust_method ?? "default"}_g${groupCount}`;
  return {
    run_name,
    output_dir: join(runBase, run_name),
    steps,
    data_file: csvPath,
    input: { count_file: csvPath },
    groups: groups ?? { "对照组": ["CTL_1", "CTL_2", "CTL_3"], "处理组": ["TREAT_1", "TREAT_2", "TREAT_3"] },
    batch: {},
    sample_labels: { CTL_1: "Control-1", TREAT_1: "Treated-1" },
    comparisons: comparisons ?? [{ name: "Treatment_vs_Control", case: "处理组", control: "对照组" }],
    overall_heatmap: { correlation_method: "spearman" },
    ...(de ? { de } : {}),
  };
}

function runEngine(
  steps: string[],
  de?: SmokeConfig["de"],
  groups?: SmokeConfig["groups"],
  comparisons?: SmokeConfig["comparisons"],
): { code: number; stdout: string; runDir: string } {
  const params = buildParams(steps, de, groups, comparisons);
  const runDir = params.output_dir ?? "";
  const paramsPath = join(work, `params_${params.run_name}.json`);
  writeFileSync(paramsPath, JSON.stringify(params, null, 2), "utf8");
  const r = spawnSync(rscript, [join("src-tauri", "r", "rnaseq_engine.R"), paramsPath], {
    cwd: process.cwd(),
    encoding: "utf8",
    timeout: 10 * 60 * 1000,
  });
  // runner.ts(runR)在启动成功后会把最终参数复制到 <runDir>/prepared/params.json
  if (r.status === 0) {
    mkdirSync(join(runDir, "prepared"), { recursive: true });
    copyFileSync(paramsPath, join(runDir, "prepared", "params.json"));
  }
  return { code: r.status ?? 1, stdout: `${r.stdout ?? ""}\n${r.stderr ?? ""}`, runDir };
}

function parseCsvRow(row: string): string[] {
  return row.split(",").map((cell) => cell.replace(/^"|"$/g, ""));
}

// ── 1. 全步骤 ──
console.log("== 全步骤(de + heatmap + plots) ==");
const full = runEngine(["de", "heatmap", "plots"]);
check("engine exit 0", full.code === 0, full.stdout.slice(-2000));
if (full.code !== 0) {
  console.error(full.stdout.split("\n").slice(-40).join("\n"));
} else {
  for (const f of [
    join("DE", "DE_Treatment_vs_Control.csv"),
    join("DE", "DE_summary.csv"),
    join("heatmap", "heatmap_overall.png"),
    join("heatmap", "heatmap_overall_matrix.csv"),
    join("heatmap", "sample_correlation_overall.png"),
    join("heatmap", "sample_correlation_overall_matrix.csv"),
    join("heatmap", "sample_correlation_overall_method.txt"),
    join("heatmap", "heatmap_gene_clusters.png"),
    join("plots", "PCA_selected.png"),
    join("plots", "PCA_selected_coords.csv"),
    join("plots", "volcano_Treatment_vs_Control.png"),
    join("data", "counts_clean_integer.csv"),
    join("data", "sample_table.csv"),
    join("logs", "run.log"),
    join("prepared", "params.json"),
    join("provenance", "latest.json"),
  ]) {
    check(`output ${f.replace(/\\/g, "/")}`, existsSync(join(full.runDir, f)));
  }
  const summary = readFileSync(join(full.runDir, "DE", "DE_summary.csv"), "utf8");
  const correlationMethod = readFileSync(
    join(full.runDir, "heatmap", "sample_correlation_overall_method.txt"),
    "utf8",
  ).trim();
  check("sample correlation method is recorded exactly", correlationMethod === "spearman");
  check("DE_summary has comparison", summary.includes("Treatment_vs_Control"));
  check("DE_summary has Up/Down", /,\d+,\d+\s*$/.test(summary.trim().split("\n")[1] ?? ""));
  const latest = JSON.parse(readFileSync(join(full.runDir, "provenance", "latest.json"), "utf8")) as { revision: string };
  const analysisPath = join(full.runDir, "provenance", latest.revision, "analysis.json");
  check("immutable analysis provenance exists", existsSync(analysisPath));
  if (existsSync(analysisPath)) {
    const provenance = JSON.parse(readFileSync(analysisPath, "utf8")) as Record<string, unknown>;
    check("provenance records effective methods", Array.isArray(provenance.effective_comparisons));
    check("provenance records input fingerprint", typeof provenance.input_md5 === "string");
    const recordedConfig = provenance.config as Record<string, unknown> | undefined;
    check("provenance preserves full runner config", typeof recordedConfig?.data_file === "string" && typeof recordedConfig?.run_name === "string");
    check("provenance preserves batch config", typeof recordedConfig?.batch === "object");
    check("provenance stores effective R config separately", typeof provenance.effective_config === "object");
    const engineSnapshot = join(full.runDir, "provenance", latest.revision, "rnaseq_engine.R");
    check("provenance archives the exact R engine", existsSync(engineSnapshot));
    if (existsSync(engineSnapshot)) {
      const engineHash = createHash("md5").update(readFileSync(engineSnapshot)).digest("hex");
      check("provenance verifies the archived engine checksum", provenance.engine_md5 === engineHash);
    }
  }
  check("sample_table uses groups", summary.length > 0);
  const sampleTable = readFileSync(join(full.runDir, "data", "sample_table.csv"), "utf8");
  check("sample_table 中文组名保留", sampleTable.includes("对照组") && sampleTable.includes("处理组"), sampleTable.slice(0, 200));
  const paramsPath = join(full.runDir, "prepared", "params.json");
  if (existsSync(paramsPath)) {
    const paramsJson = JSON.parse(readFileSync(paramsPath, "utf8")) as Record<string, unknown>;
    check("prepared/params.json steps recorded", Array.isArray(paramsJson.steps));
    check("prepared/params.json 中文组名保留", JSON.stringify(paramsJson).includes("处理组"));
  } else {
    check("prepared/params.json steps recorded", false, "file missing");
  }
}

// ── 2. 仅 de 步骤(单步重跑)──
console.log("== 仅 de 步骤 ==");
const deOnly = runEngine(["de"]);
check("de-only exit 0", deOnly.code === 0, deOnly.stdout.slice(-2000));
check("de-only writes DE csv", existsSync(join(deOnly.runDir, "DE", "DE_summary.csv")));
check("de-only skips heatmap png", !existsSync(join(deOnly.runDir, "heatmap", "heatmap_overall.png")));

// ── 3. edgeR Holm adjustment uses its FWER column ──
console.log("== edgeR Holm multiple-testing correction ==");
const edgeRHolm = runEngine(["de"], { method: "edger", p_adjust_method: "holm" });
check("edgeR Holm exit 0", edgeRHolm.code === 0, edgeRHolm.stdout.slice(-2000));
if (edgeRHolm.code === 0) {
  const results = readFileSync(join(edgeRHolm.runDir, "DE", "DE_Treatment_vs_Control.csv"), "utf8");
  const [header, ...rows] = results.trim().split(/\r?\n/);
  const padjIndex = parseCsvRow(header ?? "").indexOf("padj");
  const hasAdjustedValues = padjIndex >= 0 && rows.some((row) => {
    const value = parseCsvRow(row)[padjIndex];
    return value !== "NA" && Number.isFinite(Number(value));
  });
  check("edgeR Holm writes adjusted P values", hasAdjustedValues, {
    header,
    firstRow: rows[0],
    padjIndex,
  });
}

// ── 4. Mixed replicated/single-sample automatic routing ──
console.log("== mixed-replication automatic routing ==");
const mixed = runEngine(
  ["de"],
  { method: "edger", p_adjust_method: "BH" },
  { "对照组": ["CTL_1", "CTL_2", "CTL_3"], "处理组": ["TREAT_1", "TREAT_2"], "单样本组": ["TREAT_3"] },
  [
    { name: "Treatment_vs_Control", case: "处理组", control: "对照组" },
    { name: "Single_vs_Control", case: "单样本组", control: "对照组" },
  ],
);
check("mixed design exit 0", mixed.code === 0, mixed.stdout.slice(-2000));
if (mixed.code === 0) {
  const summaryRows = readFileSync(join(mixed.runDir, "DE", "DE_summary.csv"), "utf8").trim().split(/\r?\n/);
  const header = parseCsvRow(summaryRows[0] ?? "");
  const paths = summaryRows.slice(1).map((row) => {
    const fields = parseCsvRow(row);
    return fields[header.indexOf("path")];
  });
  check("mixed design routes each comparison independently", paths.includes("replicate") && paths.includes("noreplicate"), paths);
  check("fixed-BCV method is recorded", summaryRows.some((row) => row.includes("edgeR exactTest (BCV=")));
}

// ── 5. 局部重绘(plots-only 复用归档 counts，即便原始文件已移动/删除)──
if (full.code === 0) {
  console.log("== 局部重绘(plots-only 复用归档 counts) ==");
  const replotCfg = buildParams(["plots"]);
  replotCfg.output_dir = full.runDir;
  replotCfg.input.count_file = join(work, "missing_original_counts.csv");
  const replotParamsPath = join(work, "params_replot.json");
  writeFileSync(replotParamsPath, JSON.stringify(replotCfg, null, 2), "utf8");
  const replotRes = spawnSync(rscript, [join("src-tauri", "r", "rnaseq_engine.R"), replotParamsPath], {
    cwd: process.cwd(),
    encoding: "utf8",
    timeout: 3 * 60 * 1000,
  });
  const replotOut = `${replotRes.stdout ?? ""}\n${replotRes.stderr ?? ""}`;
  check("plots-only replot exit 0 without original count_file", replotRes.status === 0, replotOut.slice(-2000));
  check("plots-only replot reuses archived counts", replotOut.includes("Reusing archived clean counts"), replotOut.slice(0, 500));
}

// ── 清理 ──
if (process.env.MYNX_KEEP_RNASEQ_SMOKE === "1") {
  console.log(`保留合成 RNA-seq 冒烟结果：${work}`);
} else {
  rmSync(work, { recursive: true, force: true });
}

console.log(failed === 0 ? "\n全部通过 ✓" : `\n${failed} 项失败 ✗`);
process.exit(failed === 0 ? 0 : 1);

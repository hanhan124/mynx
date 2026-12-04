args <- commandArgs(trailingOnly = TRUE)
if (length(args) != 1L) stop("Usage: Rscript qpcr-plot-smoke.R <qpcr_plot_runner.R>")
runner <- normalizePath(args[[1]], winslash = "/", mustWork = TRUE)
if (!requireNamespace("jsonlite", quietly = TRUE)) stop("jsonlite is required")
if (!requireNamespace("openxlsx", quietly = TRUE)) stop("openxlsx is required")

`%||%` <- function(x, y) if (is.null(x) || length(x) == 0) y else x
rscript <- Sys.which("Rscript")
if (!nzchar(rscript)) rscript <- file.path(R.home("bin"), "Rscript")
keep_artifacts <- identical(Sys.getenv("MYNX_QPCR_KEEP_SMOKE"), "1")
smoke_parent <- if (keep_artifacts) Sys.getenv("TEMP", tempdir()) else tempdir()
root <- tempfile("mynx-qpcr-stats-", tmpdir = smoke_parent)
dir.create(root)
on.exit(if (!keep_artifacts) unlink(root, recursive = TRUE), add = TRUE)

bar_options <- list(
  title = NULL, titleItalic = TRUE, titleGap = 8, xLabelSize = 12,
  xLabelGap = 6, yLabelGap = 8, xTickGap = 4, yTickGap = 4,
  margins = c(20, 15, 10, 10), axisXWidth = 1, axisYWidth = 1,
  tickWidth = 1, ticksInward = FALSE, yMax = NULL, yScientific = "auto",
  pointSize = 1.6, pointColor = "#000000", pointJitter = 0.08,
  errorType = "sd", errorCapWidth = 0.5, barOutline = TRUE,
  bracketGap = 0.05, bracketHeight = 0.025, statScale = "log2", adjustmentScope = "all-tests",
  referenceItalic = TRUE,
  groups = character(), zip = FALSE
)

base_config <- function(output, rows, groups) list(
  filePath = "", sheetName = "Expression", outputDir = output,
  outputPrefix = "qpcr", kind = "bar", format = "png", width = 76 / 25.4,
  height = 102 / 25.4, dpi = 120, gene = "ALL", barFill = "#0072B2",
  barBorder = "#000000", barBorderWidth = 0.3, barWidth = 0,
  errorWidth = 0.5, errorCap = 0.15, errorColor = "#111827",
  showRawPoints = FALSE, showXTick = TRUE, xAngle = 0, tickLength = 3,
  titleSize = 26, yLabelSize = 15, yTickSize = 13, xTickSize = 14,
  xLabel = "", yLabel = "Relative expression", wrapPlus = FALSE,
  autoSize = FALSE, enableStats = TRUE, showStats = FALSE, sigMode = "all",
  controlGroup = groups[[1]], statTest = "auto", pAdjustMethod = "holm",
  labelStyle = "p", showNs = TRUE, bracketWidth = 0.35,
  bracketTextSize = 17, bracketLabelGap = 0.025, bracketStep = 0.12,
  customPairs = list(), installMissing = FALSE, barOptions = bar_options,
  expression = list(sheet = "Expression", sheets = "Expression", rows = rows),
  previewGene = NULL, singleGene = NULL, referenceGene = NULL, normalization = NULL
)

run_export <- function(name, config) {
  output <- file.path(root, name)
  dir.create(output)
  config$outputDir <- normalizePath(output, winslash = "/")
  parameter_path <- file.path(output, "params.json")
  jsonlite::write_json(config, parameter_path, auto_unbox = TRUE, null = "null", digits = 16)
  lines <- system2(rscript, c(shQuote(runner), shQuote(parameter_path)), stdout = TRUE, stderr = TRUE)
  status <- attr(lines, "status") %||% 0L
  if (status != 0L) stop(paste(c("R plot runner failed:", lines), collapse = "\n"))
  report_path <- file.path(output, "statistical_report.xlsx")
  if (!file.exists(report_path)) stop("Statistics report was not generated")
  list(output = output, log = lines,
    comparisons = openxlsx::read.xlsx(report_path, sheet = "Comparisons"),
    descriptives = openxlsx::read.xlsx(report_path, sheet = "Descriptives"),
    methods = paste(openxlsx::read.xlsx(report_path, sheet = "Methods")$Methods, collapse = "\n"))
}

replicates <- list(
  list(gene = "GENE_A", group = "Control", average = 99, stdev = 0.1, repeats = c(0.9, 1.0, 1.1)),
  list(gene = "GENE_A", group = "Low", average = 2, stdev = 0.2, repeats = c(1.8, 2.0, 2.2)),
  list(gene = "GENE_A", group = "High", average = 4, stdev = 0.4, repeats = c(3.6, 4.0, 4.4)),
  list(gene = "GENE_B", group = "Control", average = 1, stdev = 0.1, repeats = c(0.9, 1.0, 1.1)),
  list(gene = "GENE_B", group = "Low", average = 2, stdev = 0.2, repeats = c(1.8, 2.0, 2.2)),
  list(gene = "GENE_B", group = "High", average = 4, stdev = 0.4, repeats = c(3.6, 4.0, 4.4))
)
main_config <- base_config(file.path(root, "replicates"), replicates, c("Control", "Low", "High"))
main_config$referenceGene <- "TBP"
main_config$yLabel <- "Normalized to TBP"
main <- run_export("replicates", main_config)
stopifnot(nrow(main$comparisons) == 6L)
stopifnot(all(main$comparisons$Test == "Tukey HSD"))
stopifnot(all(main$comparisons$Omnibus_test == "One-way ANOVA"))
stopifnot(all(main$comparisons$TestScale == "log2(expression)"))
stopifnot(all(is.na(main$comparisons$P_raw)), all(is.finite(main$comparisons$P_adj)))
stopifnot(all(is.finite(main$comparisons$P_adj_within_gene)))
stopifnot(all(main$comparisons$P_adj >= main$comparisons$P_adj_within_gene))
omnibus <- main$comparisons[!duplicated(main$comparisons$Gene), c("Gene", "Omnibus_P", "Omnibus_P_adj")]
expected_omnibus <- stats::p.adjust(omnibus$Omnibus_P, method = "holm")
stopifnot(isTRUE(all.equal(omnibus$Omnibus_P_adj, unname(expected_omnibus))))
stopifnot(abs(main$comparisons$TestMeanDiff[[1]] - 1) < 1e-8)
stopifnot(abs(main$comparisons$MeanDiff[[1]] - 1) < 1e-8)
planned_config <- base_config(file.path(root, "planned"), replicates[1:3], c("Control", "Low", "High"))
planned_config$sigMode <- "vs_first"
planned <- run_export("planned", planned_config)
stopifnot(all(grepl("Welch t", planned$comparisons$Test, fixed = TRUE)))
stopifnot(all(planned$comparisons$Omnibus_test == ""))
stopifnot(all(is.finite(planned$comparisons$P_raw)), all(is.finite(planned$comparisons$P_adj)))
planned_anova_config <- base_config(file.path(root, "planned-anova"), replicates[1:3], c("Control", "Low", "High"))
planned_anova_config$sigMode <- "vs_first"
planned_anova_config$statTest <- "anova"
planned_anova <- run_export("planned-anova", planned_anova_config)
stopifnot(all(grepl("Welch t", planned_anova$comparisons$Test, fixed = TRUE)))
stopifnot(any(grepl("planned comparison (", planned_anova$log, fixed = TRUE)))

adjacent_config <- base_config(file.path(root, "adjacent"), replicates, c("Control", "Low", "High"))
adjacent_config$sigMode <- "adjacent"
adjacent <- run_export("adjacent", adjacent_config)
stopifnot(nrow(adjacent$comparisons) == 4L)
stopifnot(all(adjacent$comparisons$Test == "Tukey HSD"))
stopifnot(all(adjacent$comparisons$Omnibus_test == "One-way ANOVA"))

gene_pair_config <- base_config(file.path(root, "gene-pair"), replicates, c("Control", "Low", "High"))
gene_pair_config$sigMode <- "custom"
gene_pair_config$customPairs <- list(list(gene = "GENE_A", control = "Control", treatment = "Low"))
gene_pair <- run_export("gene-pair", gene_pair_config)
stopifnot(nrow(gene_pair$comparisons) == 1L)
stopifnot(identical(gene_pair$comparisons$Gene, "GENE_A"))

rank_rows <- list(
  list(gene = "RANK", group = "Control", average = 3.6, stdev = 2.51, repeats = c(1, 2, 3, 5, 7)),
  list(gene = "RANK", group = "Treatment", average = 4.4, stdev = 2.30, repeats = c(2, 3, 4, 5, 8))
)
rank_config <- base_config(file.path(root, "wilcoxon"), rank_rows, c("Control", "Treatment"))
rank_config$sigMode <- "vs_first"
rank_config$statTest <- "wilcox.test"
rank_config$barOptions$statScale <- "raw"
rank_result <- run_export("wilcoxon", rank_config)
rank_comparison <- rank_result$comparisons[1, ]
expected_delta <- mean(sign(outer(rank_rows[[2]]$repeats, rank_rows[[1]]$repeats, `-`)))
expected_shift <- median(as.vector(outer(rank_rows[[2]]$repeats, rank_rows[[1]]$repeats, `-`)))
stopifnot(abs(rank_comparison$Location_shift - expected_shift) < 1e-10)
stopifnot(nzchar(rank_comparison$Location_shift_type))
stopifnot(all(is.finite(c(rank_comparison$CI95_low, rank_comparison$CI95_high))))
stopifnot(nzchar(rank_comparison$CI95_type))
stopifnot(abs(rank_comparison$Effect_size - expected_delta) < 1e-10)
stopifnot(nzchar(rank_comparison$Effect_size_type))
stopifnot(all(is.finite(c(rank_comparison$Effect_CI95_low, rank_comparison$Effect_CI95_high))))
stopifnot(is.na(rank_comparison$Cohen_d), is.na(rank_comparison$Hedges_g))

kw_rows <- c(rank_rows, list(
  list(gene = "RANK", group = "High", average = 7.2, stdev = 2.17, repeats = c(4, 6, 7, 9, 10))
))
kw_config <- base_config(file.path(root, "kruskal"), kw_rows, c("Control", "Treatment", "High"))
kw_config$statTest <- "kruskal.test"
kw_config$barOptions$statScale <- "raw"
kw_result <- run_export("kruskal", kw_config)
stopifnot(all(kw_result$comparisons$Omnibus_test == "Kruskal-Wallis"))
stopifnot(all(is.finite(kw_result$comparisons$Omnibus_effect_size)))
kw_h <- unname(stats::kruskal.test(lapply(kw_rows, `[[`, "repeats"))$statistic)
expected_eta_h <- (kw_h - length(kw_rows) + 1) /
  (sum(lengths(lapply(kw_rows, `[[`, "repeats"))) - length(kw_rows))
stopifnot(abs(kw_result$comparisons$Omnibus_effect_size[[1]] - expected_eta_h) < 1e-10)
stopifnot(grepl("eta2_H", kw_result$comparisons$Omnibus_effect_size_type[[1]], fixed = TRUE))
stopifnot(all(is.finite(kw_result$comparisons$Omnibus_effect_CI95_low)))
stopifnot(all(is.finite(kw_result$comparisons$Omnibus_effect_CI95_high)))
stopifnot(all(is.na(kw_result$comparisons$Cohen_d)), all(is.na(kw_result$comparisons$Hedges_g)))
stopifnot(grepl("Bootstrap", kw_result$methods, fixed = TRUE))

qc <- main$descriptives[main$descriptives$Gene == "GENE_A" & main$descriptives$Group == "Control", ]
stopifnot(qc$Plot_mean == 1, qc$Supplied_Average == 99)
repeat_only <- list(
  list(gene = "REPEAT_ONLY", group = "Control", average = NA_real_, stdev = NA_real_, repeats = c(0.8, 1.2)),
  list(gene = "REPEAT_ONLY", group = "Treatment", average = NA_real_, stdev = NA_real_, repeats = c(1.8, 2.2))
)
computed_summaries <- run_export("repeat-only", base_config(file.path(root, "repeat-only"), repeat_only, c("Control", "Treatment")))
stopifnot(all(is.na(computed_summaries$descriptives$Supplied_Average)))
stopifnot(all(is.finite(computed_summaries$descriptives$Plot_mean)))
stopifnot(all(computed_summaries$descriptives$Repeat_count == 2L))
stopifnot(file.exists(file.path(main$output, "1-GENE_A.png")))

unconfirmed_config <- base_config(file.path(root, "unconfirmed"), replicates[1:3], c("Control", "Low", "High"))
unconfirmed_config$enableStats <- FALSE
unconfirmed <- run_export("unconfirmed", unconfirmed_config)
stopifnot(nrow(unconfirmed$comparisons) == 1L, identical(names(unconfirmed$comparisons), "Status"))

zero_rows <- list(
  list(gene = "ZERO", group = "Control", average = 0, stdev = 0, repeats = c(0, 0, 0)),
  list(gene = "ZERO", group = "Treatment", average = 1, stdev = 0.1, repeats = c(0.9, 1, 1.1))
)
zero <- run_export("zero", base_config(file.path(root, "zero"), zero_rows, c("Control", "Treatment")))
stopifnot(all(is.na(zero$comparisons$P_adj)))
stopifnot(all(grepl("log2", zero$comparisons$Status, fixed = TRUE)))

incomplete_groups <- list(
  list(gene = "INCOMPLETE", group = "A", average = 1, stdev = 0.1, repeats = c(0.9, 1.1)),
  list(gene = "INCOMPLETE", group = "B", average = 2, stdev = 0.1, repeats = c(1.9, 2.1)),
  list(gene = "INCOMPLETE", group = "C", average = 4, stdev = 0, repeats = 4)
)
incomplete_config <- base_config(file.path(root, "incomplete"), incomplete_groups, c("A", "B", "C"))
incomplete_config$statTest <- "welch.anova"
incomplete <- run_export("incomplete", incomplete_config)
stopifnot(all(is.na(incomplete$comparisons$Omnibus_P)))
stopifnot(all(nchar(incomplete$comparisons$Omnibus_status) > 0L))
stopifnot(is.finite(incomplete$comparisons$P_raw[incomplete$comparisons$Group_1 == "A" & incomplete$comparisons$Group_2 == "B"]))

incomplete_auto_config <- base_config(file.path(root, "incomplete-auto"), incomplete_groups, c("A", "B", "C"))
incomplete_auto <- run_export("incomplete-auto", incomplete_auto_config)
stopifnot(all(is.na(incomplete_auto$comparisons$Omnibus_P)))
stopifnot(all(nzchar(incomplete_auto$comparisons$Omnibus_status)))
stopifnot(is.finite(incomplete_auto$comparisons$P_raw[incomplete_auto$comparisons$Group_1 == "A" & incomplete_auto$comparisons$Group_2 == "B"]))

summary_rows <- list(
  list(gene = "SUMMARY", group = "Control", average = 1, stdev = 0.2, repeats = numeric()),
  list(gene = "SUMMARY", group = "Treatment", average = 2, stdev = 0.3, repeats = numeric())
)
summary_only <- run_export("summary-only", base_config(file.path(root, "summary-only"), summary_rows, c("Control", "Treatment")))
stopifnot(nrow(summary_only$comparisons) == 1L, is.na(summary_only$comparisons$P_adj))
stopifnot(all(summary_only$descriptives$Repeat_count == 0L))

many_groups <- paste0("Dose ", seq_len(10))
many_rows <- lapply(seq_along(many_groups), function(i) list(
  gene = "STRESS", group = many_groups[[i]], average = 2^i,
  stdev = 0.1 * 2^i, repeats = c(0.9, 1, 1.1) * 2^i
))
stress_config <- base_config(file.path(root, "many-groups"), many_rows, many_groups)
stress_config$showStats <- TRUE
stress_time <- system.time(stress <- run_export("many-groups", stress_config))["elapsed"]
stopifnot(nrow(stress$comparisons) == choose(length(many_groups), 2L))
stopifnot(any(grepl("[WARN]", stress$log, fixed = TRUE)))
stopifnot(any(grepl("30", stress$log, fixed = TRUE)))
message(sprintf("10-group, 45-comparison export completed in %.2f s", stress_time))

if (keep_artifacts) message("Smoke artifacts: ", root)
message("qPCR plot statistics smoke checks passed")

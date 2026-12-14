#!/usr/bin/env Rscript
options(rnaseq.no_run = TRUE)
root <- normalizePath(getwd(), mustWork = TRUE)
source(file.path(root, "src-tauri", "r", "rnaseq_engine.R"))

required <- c("DESeq2", "edgeR", "limma")
missing <- required[!vapply(required, requireNamespace, logical(1), quietly = TRUE)]
if (length(missing)) stop("Numeric benchmark needs R packages: ", paste(missing, collapse = ", "))

set.seed(20261214)
gene_count <- 400L
sample_names <- c(paste0("Control_", 1:3), paste0("Case_", 1:3))
baseline <- exp(runif(gene_count, log(8), log(1200)))
sample_factors <- c(0.72, 0.93, 1.17, 0.81, 1.08, 1.31)
fold_changes <- c(rep(3, 40), rep(1 / 3, 40), rep(1, gene_count - 80))
counts <- vapply(seq_along(sample_names), function(index) {
  effect <- if (index > 3) fold_changes else 1
  rnbinom(gene_count, mu = baseline * sample_factors[index] * effect, size = 8)
}, numeric(gene_count))
rownames(counts) <- paste0("Gene", seq_len(gene_count))
colnames(counts) <- sample_names

work_dir <- tempfile("mynx-rnaseq-numeric-")
dir.create(work_dir)
count_path <- file.path(work_dir, "counts.csv")
utils::write.csv(data.frame(gene = rownames(counts), counts, check.names = FALSE),
                 count_path, row.names = FALSE, quote = TRUE)

base_config <- CONFIG
base_config$input$count_file <- count_path
base_config$input$gene_col <- 1L
base_config$groups <- list(Control = sample_names[1:3], Case = sample_names[4:6])
base_config$batch <- NULL
base_config$comparisons <- list(list(name = "Case_vs_Control", case = "Case", control = "Control"))
base_config$steps <- "de"

reference_result <- function(method, cfg, raw_counts, batch_labels = NULL) {
  grp <- factor(c(rep("Control", 3), rep("Case", 3)), levels = c("Control", "Case"))
  col_data <- data.frame(group = grp, row.names = colnames(raw_counts))
  if (!is.null(batch_labels)) col_data$batch <- factor(batch_labels[colnames(raw_counts)])
  design_formula <- if (is.null(batch_labels)) ~ grp else ~ batch + group
  if (!is.null(batch_labels)) {
    col_data$group <- grp
    design <- stats::model.matrix(design_formula, col_data)
  } else {
    design <- stats::model.matrix(design_formula)
  }
  keep <- filter_genes(raw_counts, grp, cfg$de$filter, design)
  filtered <- raw_counts[keep, , drop = FALSE]
  adjust <- nz(cfg$de$p_adjust_method, "BH")

  if (identical(method, "deseq2")) {
    sample_data <- col_data[colnames(filtered), , drop = FALSE]
    dds_design <- if (is.null(batch_labels)) ~ group else ~ batch + group
    dds <- DESeq2::DESeqDataSetFromMatrix(filtered, sample_data, dds_design)
    dds <- DESeq2::DESeq(dds, fitType = cfg$de$fit_type, quiet = TRUE)
    result <- DESeq2::results(
      dds,
      contrast = c("group", "Case", "Control"),
      alpha = cfg$de$padj,
      lfcThreshold = 0,
      pAdjustMethod = adjust,
      independentFiltering = !identical(cfg$de$independent_filtering, FALSE),
      cooksCutoff = !identical(cfg$de$cooks_cutoff, FALSE)
    )
    return(data.frame(gene = rownames(result), log2FC = result$log2FoldChange,
                      pvalue = result$pvalue, padj = result$padj, check.names = FALSE))
  }

  y <- edgeR::DGEList(raw_counts, group = grp)
  y <- y[keep, , keep.lib.sizes = FALSE]
  y <- norm_lib(y, cfg$de$norm_method)
  if (identical(method, "edger")) {
    y <- edgeR::estimateDisp(y, design)
    fit <- edgeR::glmQLFit(y, design, robust = TRUE)
    test <- edgeR::glmQLFTest(
      fit, coef = if (is.null(batch_labels)) "grpCase" else "groupCase"
    )
    table <- edgeR::topTags(test, n = Inf, sort.by = "none", adjust.method = adjust)$table
    return(data.frame(gene = rownames(table), log2FC = table$logFC,
                      pvalue = table$PValue, padj = edger_adjusted_p(table), check.names = FALSE))
  }

  voom_data <- limma::voom(y, design, plot = FALSE)
  fit <- limma::eBayes(limma::lmFit(voom_data, design), robust = TRUE)
  table <- limma::topTable(fit, coef = if (is.null(batch_labels)) "grpCase" else "groupCase", number = Inf,
                           sort.by = "none", adjust.method = adjust)
  data.frame(gene = rownames(table), log2FC = table$logFC,
             pvalue = table$P.Value, padj = table$adj.P.Val, check.names = FALSE)
}

metrics <- c("log2FC", "pvalue", "padj")
tolerances <- c(log2FC = 1e-8, pvalue = 1e-10, padj = 1e-10)
for (method in c("deseq2", "edger", "limma_voom")) {
  cfg <- base_config
  cfg$de$method <- method
  cfg$de$p_adjust_method <- "BH"
  cfg$de$shrink <- "none"
  cfg$output_dir <- file.path(work_dir, method)
  run_pipeline(cfg, "de")

  observed_path <- file.path(cfg$output_dir, "DE", "DE_Case_vs_Control.csv")
  observed <- utils::read.csv(observed_path, check.names = FALSE, stringsAsFactors = FALSE)
  observed <- observed[, c("gene", metrics), drop = FALSE]
  filtered_counts <- clean_counts(cfg)
  reference <- reference_result(method, cfg, filtered_counts)
  reference <- reference[match(observed$gene, reference$gene), , drop = FALSE]

  if (!identical(observed$gene, reference$gene)) {
    stop(method, ": result gene ordering or tested-gene set differs from direct reference")
  }
  for (metric in metrics) {
    actual <- observed[[metric]]
    expected <- reference[[metric]]
    if (!identical(is.na(actual), is.na(expected))) stop(method, ": ", metric, " NA pattern differs")
    valid <- !is.na(actual) & !is.na(expected)
    max_delta <- if (any(valid)) max(abs(actual[valid] - expected[valid])) else 0
    cat(sprintf("%-10s %-7s max_abs_delta=%.3g tolerance=%.1g\n",
                method, metric, max_delta, tolerances[[metric]]))
    if (max_delta > tolerances[[metric]]) stop(method, ": ", metric, " exceeds numeric tolerance")
  }
}

compare_numeric_results <- function(observed, reference, label) {
  observed <- observed[, c("gene", metrics), drop = FALSE]
  reference <- reference[match(observed$gene, reference$gene), , drop = FALSE]
  if (!identical(observed$gene, reference$gene)) {
    stop(label, ": result gene ordering or tested-gene set differs from direct reference")
  }
  for (metric in metrics) {
    actual <- observed[[metric]]
    expected <- reference[[metric]]
    if (!identical(is.na(actual), is.na(expected))) stop(label, ": ", metric, " NA pattern differs")
    valid <- !is.na(actual) & !is.na(expected)
    max_delta <- if (any(valid)) max(abs(actual[valid] - expected[valid])) else 0
    cat(sprintf("%-24s %-7s max_abs_delta=%.3g tolerance=%.1g\n",
                label, metric, max_delta, tolerances[[metric]]))
    if (max_delta > tolerances[[metric]]) {
      index <- which.max(abs(actual - expected))
      print(data.frame(gene = observed$gene[index], observed = actual[index], reference = expected[index]))
      stop(label, ": ", metric, " exceeds numeric tolerance")
    }
  }
}

fixed_bcv_groups <- list(
  Case_single = "Case_1",
  Control_replicates = c("Control_1", "Control_2", "Control_3")
)
fixed_bcv_config <- base_config
fixed_bcv_config$groups <- fixed_bcv_groups
fixed_bcv_config$comparisons <- list(list(
  name = "Single_case_vs_replicates",
  case = "Case_single",
  control = "Control_replicates"
))
fixed_bcv_config$de$bcv <- 0.4
fixed_bcv_config$de$method <- "edger"
fixed_bcv_config$de$shrink <- "none"
fixed_bcv_config$de$use_batch <- FALSE
fixed_bcv_config$output_dir <- file.path(work_dir, "fixed-bcv-case-single")
run_pipeline(fixed_bcv_config, "de")
fixed_bcv_observed <- utils::read.csv(
  file.path(fixed_bcv_config$output_dir, "DE", "DE_Single_case_vs_replicates.csv"),
  check.names = FALSE, stringsAsFactors = FALSE
)
fixed_bcv_grp <- factor(c(rep("Control", 3), "Case"), levels = c("Control", "Case"))
fixed_bcv_filtered <- clean_counts(fixed_bcv_config)[
  , c("Control_1", "Control_2", "Control_3", "Case_1"), drop = FALSE
]
fixed_bcv_keep <- filter_genes(fixed_bcv_filtered, fixed_bcv_grp, fixed_bcv_config$de$filter)
fixed_bcv_ordered <- fixed_bcv_filtered[, c("Control_1", "Control_2", "Control_3", "Case_1"), drop = FALSE]
fixed_bcv_y <- edgeR::DGEList(fixed_bcv_ordered[fixed_bcv_keep, , drop = FALSE], group = fixed_bcv_grp)
fixed_bcv_y <- norm_lib(fixed_bcv_y, fixed_bcv_config$de$norm_method)
fixed_bcv_adjust <- nz(fixed_bcv_config$de$p_adjust_method, "BH")
fixed_bcv_reference <- edgeR::exactTest(
  fixed_bcv_y, pair = c("Control", "Case"), dispersion = fixed_bcv_config$de$bcv^2
)
fixed_bcv_table <- edgeR::topTags(
  fixed_bcv_reference, n = Inf, sort.by = "none", adjust.method = fixed_bcv_adjust
)$table
compare_numeric_results(
  fixed_bcv_observed,
  data.frame(gene = rownames(fixed_bcv_table), log2FC = fixed_bcv_table$logFC,
             pvalue = fixed_bcv_table$PValue, padj = edger_adjusted_p(fixed_bcv_table)),
  "fixed-BCV case singleton"
)
fixed_bcv_summary <- utils::read.csv(
  file.path(fixed_bcv_config$output_dir, "DE", "DE_summary.csv"),
  stringsAsFactors = FALSE
)
if (any(is.finite(fixed_bcv_observed$stat))) {
  stop("fixed-BCV exactTest scores must not be recorded as test statistics")
}
if (fixed_bcv_summary$path[1] != "noreplicate" ||
    !grepl("edgeR exactTest", fixed_bcv_summary$method[1], fixed = TRUE)) {
  stop("single-sample comparison was not reported as fixed-BCV exactTest")
}

fixed_bcv_config$groups <- rev(fixed_bcv_groups)
fixed_bcv_config$comparisons <- list(list(
  name = "Replicates_vs_single_control",
  case = "Control_replicates",
  control = "Case_single"
))
fixed_bcv_config$output_dir <- file.path(work_dir, "fixed-bcv-control-single")
run_pipeline(fixed_bcv_config, "de")
if (!file.exists(file.path(fixed_bcv_config$output_dir, "DE", "DE_Replicates_vs_single_control.csv"))) {
  stop("reverse unbalanced fixed-BCV comparison did not produce a DE table")
}
reverse_summary <- utils::read.csv(
  file.path(fixed_bcv_config$output_dir, "DE", "DE_summary.csv"),
  stringsAsFactors = FALSE
)
if (reverse_summary$path[1] != "noreplicate") stop("reverse unbalanced comparison did not use fixed BCV")
reverse_observed <- utils::read.csv(
  file.path(fixed_bcv_config$output_dir, "DE", "DE_Replicates_vs_single_control.csv"),
  check.names = FALSE, stringsAsFactors = FALSE
)
reverse_config <- fixed_bcv_config
reverse_config$groups <- list(
  Case_single = "Case_1",
  Control_replicates = c("Control_1", "Control_2", "Control_3")
)
reverse_ordered <- clean_counts(reverse_config)[
  , c("Case_1", "Control_1", "Control_2", "Control_3"), drop = FALSE
]
reverse_grp <- factor(c("Control", rep("Case", 3)), levels = c("Control", "Case"))
reverse_keep <- filter_genes(reverse_ordered, reverse_grp, reverse_config$de$filter)
reverse_y <- edgeR::DGEList(reverse_ordered[reverse_keep, , drop = FALSE], group = reverse_grp)
reverse_y <- norm_lib(reverse_y, reverse_config$de$norm_method)
reverse_test <- edgeR::exactTest(reverse_y, pair = c("Control", "Case"), dispersion = reverse_config$de$bcv^2)
reverse_table <- edgeR::topTags(
  reverse_test, n = Inf, sort.by = "none", adjust.method = nz(reverse_config$de$p_adjust_method, "BH")
)$table
compare_numeric_results(
  reverse_observed,
  data.frame(gene = rownames(reverse_table), log2FC = reverse_table$logFC,
             pvalue = reverse_table$PValue, padj = edger_adjusted_p(reverse_table)),
  "fixed-BCV control singleton"
)

singleton_config <- base_config
singleton_config$groups <- list(Control_only = "Control_1", Case_only = "Case_1")
singleton_config$comparisons <- list(list(
  name = "Case_single_vs_control_single", case = "Case_only", control = "Control_only"
))
singleton_config$de <- fixed_bcv_config$de
singleton_config$output_dir <- file.path(work_dir, "fixed-bcv-singletons")
run_pipeline(singleton_config, "de")
singleton_observed <- utils::read.csv(
  file.path(singleton_config$output_dir, "DE", "DE_Case_single_vs_control_single.csv"),
  check.names = FALSE, stringsAsFactors = FALSE
)
singleton_raw <- clean_counts(singleton_config)[, c("Control_1", "Case_1"), drop = FALSE]
singleton_group <- factor(c("Control", "Case"), levels = c("Control", "Case"))
singleton_keep <- filter_genes(singleton_raw, singleton_group, singleton_config$de$filter)
singleton_y <- edgeR::DGEList(singleton_raw[singleton_keep, , drop = FALSE], group = singleton_group)
singleton_y <- norm_lib(singleton_y, singleton_config$de$norm_method)
singleton_test <- edgeR::exactTest(
  singleton_y, pair = c("Control", "Case"), dispersion = singleton_config$de$bcv^2
)
singleton_table <- edgeR::topTags(
  singleton_test, n = Inf, sort.by = "none", adjust.method = nz(singleton_config$de$p_adjust_method, "BH")
)$table
compare_numeric_results(
  singleton_observed,
  data.frame(gene = rownames(singleton_table), log2FC = singleton_table$logFC,
             pvalue = singleton_table$PValue, padj = edger_adjusted_p(singleton_table)),
  "fixed-BCV both singletons"
)
singleton_summary <- utils::read.csv(
  file.path(singleton_config$output_dir, "DE", "DE_summary.csv"), stringsAsFactors = FALSE
)
if (singleton_summary$n_case[1] != 1 || singleton_summary$n_control[1] != 1 ||
    singleton_summary$path[1] != "noreplicate") {
  stop("one-versus-one comparison did not use the exploratory fixed-BCV path")
}

multi_names <- c("A_1", "A_2", "A_3", "B_1", "B_2", "B_3", "C_1", "C_2", "C_3")
multi_baseline <- exp(runif(gene_count, log(12), log(900)))
multi_effect <- c(rep(2.5, 35), rep(0.4, 35), rep(1, gene_count - 70))
multi_counts <- vapply(seq_along(multi_names), function(index) {
  group_index <- (index - 1L) %/% 3L
  effect <- if (group_index == 0L) 1 else if (group_index == 1L) multi_effect else 1 / multi_effect
  rnbinom(gene_count, mu = multi_baseline * (0.75 + index * 0.06) * effect, size = 9)
}, numeric(gene_count))
rownames(multi_counts) <- paste0("MultiGene", seq_len(gene_count))
colnames(multi_counts) <- multi_names
multi_count_path <- file.path(work_dir, "multi-counts.csv")
utils::write.csv(data.frame(gene = rownames(multi_counts), multi_counts, check.names = FALSE),
                 multi_count_path, row.names = FALSE, quote = TRUE)
multi_groups <- list(A = multi_names[1:3], B = multi_names[4:6], C = multi_names[7:9])
multi_comparisons <- list(
  list(name = "B_vs_A", case = "B", control = "A"),
  list(name = "C_vs_A", case = "C", control = "A"),
  list(name = "C_vs_B", case = "C", control = "B")
)

reference_global_result <- function(method, cfg, raw_counts, case, control) {
  group <- factor(rep(c("A", "B", "C"), each = 3), levels = c("A", "B", "C"))
  design <- stats::model.matrix(~ 0 + group)
  keep <- filter_genes(raw_counts, group, cfg$de$filter, design)
  filtered <- raw_counts[keep, , drop = FALSE]
  adjust <- nz(cfg$de$p_adjust_method, "BH")
  if (identical(method, "deseq2")) {
    col_data <- data.frame(group = group, row.names = colnames(filtered))
    dds <- DESeq2::DESeqDataSetFromMatrix(filtered, col_data, ~ group)
    dds <- DESeq2::DESeq(dds, fitType = cfg$de$fit_type, quiet = TRUE)
    result <- DESeq2::results(dds, contrast = c("group", case, control), alpha = cfg$de$padj,
                              pAdjustMethod = adjust, independentFiltering = TRUE,
                              cooksCutoff = TRUE)
    return(data.frame(gene = rownames(result), log2FC = result$log2FoldChange,
                      pvalue = result$pvalue, padj = result$padj, check.names = FALSE))
  }
  y <- edgeR::DGEList(filtered, group = group)
  y <- norm_lib(y, cfg$de$norm_method)
  contrast <- rep(0, ncol(design))
  names(contrast) <- colnames(design)
  contrast[paste0("group", case)] <- 1
  contrast[paste0("group", control)] <- -1
  if (identical(method, "edger")) {
    y <- edgeR::estimateDisp(y, design)
    fit <- edgeR::glmQLFit(y, design, robust = TRUE)
    test <- edgeR::glmQLFTest(fit, contrast = contrast)
    table <- edgeR::topTags(test, n = Inf, sort.by = "none", adjust.method = adjust)$table
    return(data.frame(gene = rownames(table), log2FC = table$logFC,
                      pvalue = table$PValue, padj = edger_adjusted_p(table), check.names = FALSE))
  }
  voom_data <- limma::voom(y, design, plot = FALSE)
  fit <- limma::eBayes(limma::lmFit(voom_data, design) |>
                         limma::contrasts.fit(contrasts = contrast), robust = TRUE)
  table <- limma::topTable(fit, coef = 1, number = Inf, sort.by = "none", adjust.method = adjust)
  data.frame(gene = rownames(table), log2FC = table$logFC,
             pvalue = table$P.Value, padj = table$adj.P.Val, check.names = FALSE)
}

for (method in c("deseq2", "edger", "limma_voom")) {
  cfg <- base_config
  cfg$input$count_file <- multi_count_path
  cfg$groups <- multi_groups
  cfg$comparisons <- multi_comparisons
  cfg$de$method <- method
  cfg$de$modeling_scope <- "global"
  cfg$de$shrink <- "none"
  cfg$output_dir <- file.path(work_dir, paste0("global-", method))
  run_pipeline(cfg, "de")
  raw <- clean_counts(cfg)
  summary <- utils::read.csv(file.path(cfg$output_dir, "DE", "DE_summary.csv"),
                             stringsAsFactors = FALSE)
  if (!all(grepl("global", summary$method, fixed = TRUE))) {
    stop(method, ": three-group comparisons did not report the shared global model")
  }
  for (comparison in multi_comparisons) {
    observed <- utils::read.csv(
      file.path(cfg$output_dir, "DE", paste0("DE_", comparison$name, ".csv")),
      check.names = FALSE, stringsAsFactors = FALSE
    )
    reference <- reference_global_result(method, cfg, raw, comparison$case, comparison$control)
    compare_numeric_results(observed, reference, paste("global", method, comparison$name))
  }
}

batch_labels <- stats::setNames(
  c("Batch1", "Batch1", "Batch2", "Batch1", "Batch1", "Batch2"),
  sample_names
)
batch_groups <- list(
  Batch1 = names(batch_labels)[batch_labels == "Batch1"],
  Batch2 = names(batch_labels)[batch_labels == "Batch2"]
)
for (method in c("deseq2", "edger", "limma_voom")) {
  cfg <- base_config
  cfg$groups <- list(Control = sample_names[1:3], Case = sample_names[4:6])
  cfg$batch <- batch_groups
  cfg$de$method <- method
  cfg$de$use_batch <- TRUE
  cfg$output_dir <- file.path(work_dir, paste0("batch-", method))
  run_pipeline(cfg, "de")
  observed <- utils::read.csv(
    file.path(cfg$output_dir, "DE", "DE_Case_vs_Control.csv"),
    check.names = FALSE, stringsAsFactors = FALSE
  )
  reference <- reference_result(method, cfg, clean_counts(cfg), batch_labels)
  compare_numeric_results(observed, reference, paste("balanced batch", method))
  batch_summary <- utils::read.csv(file.path(cfg$output_dir, "DE", "DE_summary.csv"),
                                   stringsAsFactors = FALSE)
  if (!grepl("+batch", batch_summary$method[1], fixed = TRUE)) {
    stop(method, ": balanced batch term was not reported in the selected model")
  }
}

unlink(work_dir, recursive = TRUE)
cat("RNA-seq numeric engine-to-package benchmarks passed\n")

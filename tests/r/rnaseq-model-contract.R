#!/usr/bin/env Rscript
root <- normalizePath(getwd(), mustWork = TRUE)
options(rnaseq.no_run = TRUE)
source(file.path(root, "src-tauri", "r", "rnaseq_engine.R"))

stopifnot(identical(edger_adjusted_p(data.frame(FDR = c(0.01, 0.2))), c(0.01, 0.2)))
stopifnot(identical(edger_adjusted_p(data.frame(FWER = c(0.02, 0.3))), c(0.02, 0.3)))
stopifnot(choose_mode(2, 2, "auto") == "replicate")
stopifnot(choose_mode(1, 3, "auto") == "noreplicate")
stopifnot(choose_mode(2, 2, "noreplicate") == "noreplicate")
top_gene_matrix <- matrix(c(1, 5, 2, 3, 4, 8), nrow = 3,
                          dimnames = list(c("g1", "g2", "g3"), c("s1", "s2")))
stopifnot(length(select_top_variable_genes(top_gene_matrix, 1)) == 1L)
stopifnot(length(select_top_variable_genes(top_gene_matrix, 0)) == 1L)
stopifnot(length(select_top_variable_genes(top_gene_matrix, "invalid")) == 1L)
stopifnot(setequal(select_top_variable_genes(top_gene_matrix, "all"), rownames(top_gene_matrix)))
stopifnot(identical(select_top_variable_genes(top_gene_matrix[FALSE, , drop = FALSE], "all"), character()))
constant_gene_matrix <- matrix(7, nrow = 1, ncol = 3,
                               dimnames = list("constant", c("s1", "s2", "s3")))
stopifnot(identical(variable_pca_genes(constant_gene_matrix), character()))
stopifnot(length(variable_pca_genes(matrix(numeric(), nrow = 0, ncol = 3))) == 0L)
stopifnot(identical(safe_pca_ntop(0, "pca-test"), 1L))
stopifnot(identical(safe_pca_ntop("invalid", "pca-test"), 1L))
stopifnot(identical(safe_pca_ntop(50, "pca-test"), 50L))
small_panel <- matrix(c(0, 4, 8, 2, 1, 5), nrow = 3,
                      dimnames = list(paste0("g", 1:3), paste0("s", 1:2)))
stopifnot(sum(filter_genes(small_panel, factor(c("Control", "Case")),
                            list(method = "min_count", min_count = 1, min_samples = 2))) == 2)
global_small_panel <- rbind(
  g1 = c(100, 110, 90, 400, 420, 380, 200, 210, 190),
  g2 = c(50, 45, 55, 70, 72, 68, 110, 105, 115),
  g3 = c(10, 12, 8, 10, 9, 11, 15, 14, 16)
)
colnames(global_small_panel) <- paste0("s", seq_len(ncol(global_small_panel)))
storage.mode(global_small_panel) <- "integer"
global_small_st <- data.frame(
  sample = colnames(global_small_panel),
  group = factor(rep(c("Control", "Case", "Other"), each = 3)),
  row.names = colnames(global_small_panel)
)
global_small_model <- fit_global_de_model(global_small_panel, global_small_st, list(
  method = "deseq2",
  filter = list(method = "none"),
  fit_type = "local",
  use_batch = FALSE
))
stopifnot(!is.null(global_small_model), nrow(global_small_model$dds) == 3L)
stopifnot(identical(validate_pca_components(c(1, 2), 2, "valid"), c(1L, 2L)))
invalid_pca_components <- lapply(list(c(0, 1), c(-1, 2), c(1, 1), c(1, 2.5), c(1, NA_real_), c(1, 3)), function(pcs) {
  tryCatch({
    validate_pca_components(pcs, 2, "invalid")
    FALSE
  }, error = function(e) grepl("two distinct positive integers", conditionMessage(e), fixed = TRUE))
})
empty_filter_error <- tryCatch({
  filter_genes(small_panel, factor(c("Control", "Case")),
               list(method = "min_count", min_count = 100, min_samples = 1))
  FALSE
}, error = function(e) grepl("No genes pass the expression filter", conditionMessage(e), fixed = TRUE))
stopifnot(identical(classify_regulation(c(0.01, NA_real_, 0.2), c(2, 2, 0), 0.05, 1),
                    c("Up", "NA", "NS")))
stopifnot(identical(validate_comparison_names(c("Case_vs_Control", "处理_vs_对照")),
                    c("Case_vs_Control", "处理_vs_对照")))
stopifnot(new_analysis_revision() != new_analysis_revision())
comparison_name_error <- tryCatch({
  validate_comparison_names(c("safe", "../outside"))
  FALSE
}, error = function(e) grepl("file-safe names", conditionMessage(e), fixed = TRUE))

stopifnot(identical(match_samples(c("S1", "S2"), c("S1", "S2"), "group"), c("S1", "S2")))
regex_assignment_error <- tryCatch({
  match_samples("S.*", c("S1", "S2"), "group")
  FALSE
}, error = function(e) grepl("exactly match", conditionMessage(e), fixed = TRUE))
batch_overlap_error <- tryCatch({
  build_sample_table(
    list(groups = list(Control = c("S1", "S2"), Case = c("S3", "S4")),
         batch = list(B1 = c("S1", "S2"), B2 = c("S2", "S3", "S4"))),
    c("S1", "S2", "S3", "S4")
  )
  FALSE
}, error = function(e) grepl("more than one batch", conditionMessage(e), fixed = TRUE))

missing_counts_path <- tempfile(fileext = ".csv")
writeLines(c("gene,S1,S2", "g1,1,NA", "g2,2,3"), missing_counts_path)
missing_counts_error <- tryCatch({
  read_counts(list(input = list(count_file = missing_counts_path, gene_col = 1L)))
  FALSE
}, error = function(e) grepl("missing or non-numeric values", conditionMessage(e)))
unlink(missing_counts_path)

zero_library_path <- tempfile(fileext = ".csv")
writeLines(c("gene,S1,S2", "g1,0,3", "g2,0,4"), zero_library_path)
zero_library_error <- tryCatch({
  read_counts(list(input = list(count_file = zero_library_path, gene_col = 1L, rounding = "round")))
  FALSE
}, error = function(e) grepl("Zero-total count samples", conditionMessage(e), fixed = TRUE))
unlink(zero_library_path)

nonfinite_counts_path <- tempfile(fileext = ".csv")
writeLines(c("gene,S1,S2", "g1,Inf,3", "g2,2,4"), nonfinite_counts_path)
nonfinite_counts_error <- tryCatch({
  read_counts(list(input = list(count_file = nonfinite_counts_path, gene_col = 1L)))
  FALSE
}, error = function(e) grepl("non-finite values", conditionMessage(e), fixed = TRUE))
unlink(nonfinite_counts_path)

negative_counts_path <- tempfile(fileext = ".csv")
writeLines(c("gene,S1,S2", "g1,-1,3", "g2,2,4"), negative_counts_path)
negative_counts_error <- tryCatch({
  read_counts(list(input = list(count_file = negative_counts_path, gene_col = 1L)))
  FALSE
}, error = function(e) grepl("Negative counts found", conditionMessage(e), fixed = TRUE))
unlink(negative_counts_path)

no_samples_path <- tempfile(fileext = ".csv")
writeLines(c("gene", "g1"), no_samples_path)
no_samples_error <- tryCatch({
  read_counts(list(input = list(count_file = no_samples_path, gene_col = 1L)))
  FALSE
}, error = function(e) grepl("at least one sample column", conditionMessage(e), fixed = TRUE))
unlink(no_samples_path)

no_genes_path <- tempfile(fileext = ".csv")
writeLines("gene,S1,S2", no_genes_path)
no_genes_error <- tryCatch({
  read_counts(list(input = list(count_file = no_genes_path, gene_col = 1L)))
  FALSE
}, error = function(e) grepl("no gene rows", conditionMessage(e), fixed = TRUE))
unlink(no_genes_path)

duplicate_sample_path <- tempfile(fileext = ".csv")
writeLines(c("gene,S1,S1", "g1,2,3", "g2,4,5"), duplicate_sample_path)
duplicate_sample_error <- tryCatch({
  read_counts(list(input = list(count_file = duplicate_sample_path, gene_col = 1L)))
  FALSE
}, error = function(e) grepl("Duplicate sample column names: S1", conditionMessage(e), fixed = TRUE))
unlink(duplicate_sample_path)

integer_overflow_path <- tempfile(fileext = ".csv")
writeLines(c("gene,S1,S2", "g1,2147483648,3", "g2,2,4"), integer_overflow_path)
integer_overflow_error <- tryCatch({
  clean_counts(list(input = list(
    count_file = integer_overflow_path,
    gene_col = 1L,
    drop_empty_gene = TRUE,
    convert_gene_ids = FALSE,
    duplicate_genes = "sum",
    rounding = "round"
  )))
  FALSE
}, error = function(e) grepl("exceed R's supported integer range", conditionMessage(e), fixed = TRUE))
unlink(integer_overflow_path)

rank_error <- tryCatch({
  validate_design_matrix(cbind(intercept = 1, duplicate = 1), "test")
  FALSE
}, error = function(e) grepl("rank deficient", conditionMessage(e)))
df_error <- tryCatch({
  validate_design_matrix(cbind(intercept = 1, group = c(0, 1)), "test")
  FALSE
}, error = function(e) grepl("no residual degrees of freedom", conditionMessage(e)))
batch_error <- tryCatch({
  usable_batch(factor(c("Control", "Control", "Case", "Case")),
               factor(c("B1", "B1", "B2", "B2")), TRUE)
  FALSE
}, error = function(e) grepl("Batch and group are confounded", conditionMessage(e)))
fixed_bcv_batch_error <- tryCatch({
  run_comparison(
    list(name = "Case_vs_Control", case = "Case", control = "Control", mode = "noreplicate"),
    matrix(10L, nrow = 1, ncol = 4, dimnames = list("g1", c("C1", "C2", "T1", "T2"))),
    data.frame(sample = c("C1", "C2", "T1", "T2"),
               group = factor(c("Control", "Control", "Case", "Case")),
               batch = factor(c("B1", "B2", "B1", "B2")),
               row.names = c("C1", "C2", "T1", "T2")),
    list(de = list(use_batch = TRUE, bcv = 0.4, p_adjust_method = "BH"))
  )
  FALSE
}, error = function(e) grepl("cannot adjust for multiple batch levels", conditionMessage(e), fixed = TRUE))
fixed_bcv_single_batch_ok <- tryCatch({
  validate_fixed_bcv_batch(factor(c("B1", "B1", "B1")), TRUE)
  TRUE
}, error = function(e) FALSE)
fixed_bcv_batch_disabled_ok <- tryCatch({
  validate_fixed_bcv_batch(factor(c("B1", "B2")), FALSE)
  TRUE
}, error = function(e) FALSE)
invalid_adjustment_error <- tryCatch({
  run_comparison(
    list(name = "Case_vs_Control", case = "Case", control = "Control", mode = "replicate"),
    matrix(10L, nrow = 1, ncol = 4, dimnames = list("g1", c("C1", "C2", "T1", "T2"))),
    data.frame(sample = c("C1", "C2", "T1", "T2"),
               group = factor(c("Control", "Control", "Case", "Case")),
               row.names = c("C1", "C2", "T1", "T2")),
    list(de = list(p_adjust_method = "not-a-method"))
  )
  FALSE
}, error = function(e) grepl("Unsupported p-adjustment method", conditionMessage(e), fixed = TRUE))
unsupported_engine_adjustments <- vapply(c("hochberg", "none", "hommel"), function(method) {
  tryCatch({
    run_comparison(
      list(name = "Case_vs_Control", case = "Case", control = "Control", mode = "replicate"),
      matrix(10L, nrow = 1, ncol = 4, dimnames = list("g1", c("C1", "C2", "T1", "T2"))),
      data.frame(sample = c("C1", "C2", "T1", "T2"),
                 group = factor(c("Control", "Control", "Case", "Case")),
                 row.names = c("C1", "C2", "T1", "T2")),
      list(de = list(p_adjust_method = method))
    )
    FALSE
  }, error = function(e) grepl("Unsupported p-adjustment method", conditionMessage(e), fixed = TRUE))
}, logical(1))
invalid_normalization_error <- tryCatch({
  norm_lib(list(), "not-a-method")
  FALSE
}, error = function(e) grepl("Unsupported normalization method", conditionMessage(e), fixed = TRUE))
bcv_error <- tryCatch({
  de_edger_noreplicate(matrix(1, nrow = 1, ncol = 2), factor(c("Control", "Case")), list(bcv = 0))
  FALSE
}, error = function(e) grepl("BCV must be a finite number greater than zero", conditionMessage(e)))
fixed_bcv_lfc_threshold_error <- tryCatch({
  run_comparison(
    list(name = "Case_vs_Control", case = "Case", control = "Control", mode = "auto"),
    matrix(10L, nrow = 1, ncol = 3, dimnames = list("g1", c("C1", "T1", "T2"))),
    data.frame(sample = c("C1", "T1", "T2"),
               group = factor(c("Control", "Case", "Case")),
               row.names = c("C1", "T1", "T2")),
    list(de = list(bcv = 0.4, lfc_threshold_test = TRUE, log2fc = 1))
  )
  FALSE
}, error = function(e) grepl("not supported by the exploratory fixed-BCV path", conditionMessage(e), fixed = TRUE))
invalid_lfc_threshold_error <- vapply(list(-1, NA_real_, Inf, "1"), function(threshold) {
  tryCatch({
    run_comparison(
      list(name = "Case_vs_Control", case = "Case", control = "Control", mode = "replicate"),
      matrix(10L, nrow = 1, ncol = 4, dimnames = list("g1", c("C1", "C2", "T1", "T2"))),
      data.frame(sample = c("C1", "C2", "T1", "T2"),
                 group = factor(c("Control", "Control", "Case", "Case")),
                 row.names = c("C1", "C2", "T1", "T2")),
      list(de = list(lfc_threshold_test = TRUE, log2fc = threshold))
    )
    FALSE
  }, error = function(e) grepl("finite non-negative log2FC", conditionMessage(e), fixed = TRUE))
}, logical(1))

stopifnot(rank_error, df_error, batch_error, bcv_error, empty_filter_error, all(unlist(invalid_pca_components)), missing_counts_error, comparison_name_error,
          regex_assignment_error, batch_overlap_error, zero_library_error, nonfinite_counts_error,
          negative_counts_error, no_samples_error, no_genes_error,
          integer_overflow_error,
          fixed_bcv_batch_error, fixed_bcv_single_batch_ok, fixed_bcv_batch_disabled_ok,
          invalid_adjustment_error, all(unsupported_engine_adjustments),
          invalid_normalization_error, duplicate_sample_error,
          fixed_bcv_lfc_threshold_error, all(invalid_lfc_threshold_error))
cat("RNA-seq method contracts passed\n")

#!/usr/bin/env Rscript

required <- c("clusterProfiler", "org.Hs.eg.db", "AnnotationDbi")
missing <- required[!vapply(required, requireNamespace, logical(1), quietly = TRUE)]
if (length(missing)) {
  cat("SKIP: local enrichment provenance requires ", paste(missing, collapse = ", "), "\n", sep = "")
  quit(save = "no", status = 0)
}

run_test <- function() {
  root <- normalizePath(getwd(), mustWork = TRUE)
  work <- tempfile("mynx-enrichment-provenance-")
  dir.create(work)
  on.exit(unlink(work, recursive = TRUE), add = TRUE)

  genes <- c(
    "TP53", "EGFR", "MYC", "BRCA1", "BRCA2", "AKT1", "BRAF", "KRAS",
    "PIK3CA", "PTEN", "CDK1", "CCND1", "JUN", "FOS", "STAT3", "MAPK1",
    "MAPK3", "RELA", "NFKB1", "TGFB1", "SMAD3", "RB1", "CDKN1A", "MDM2",
    "ATM", "CHEK2", "ESR1", "ERBB2", "VEGFA", "CDH1"
  )
  de_path <- file.path(work, "DE_Case_vs_Control.csv")
  utils::write.csv(data.frame(
    gene = genes,
    log2FC = c(rep(2, 10), rep(-2, 10), rep(0, 10)),
    pvalue = c(NA_real_, -0.1, 1.2, rep(0.001, 17), rep(0.5, 10)),
    padj = c(rep(0.01, 20), rep(0.8, 10)),
    stat = c(8, rep(NA_real_, 29)),
    regulation = c(rep("Up", 3), "NA", rep("Up", 6), rep("Down", 10), rep("NS", 10))
  ), de_path, row.names = FALSE, quote = TRUE)
  de_data <- utils::read.csv(de_path, check.names = FALSE, stringsAsFactors = FALSE)
  de_data$padj[4] <- NA_real_
  utils::write.csv(de_data, de_path, row.names = FALSE, quote = TRUE)
  output_dir <- file.path(work, "out")
  params_path <- file.path(work, "params.json")
  jsonlite::write_json(list(
    task = "local_enrich",
    mode = "ora",
    deCsv = de_path,
    sourceDeCsv = de_path,
    outputDir = output_dir,
    comparison = "Case_vs_Control",
    analysisMethod = "DESeq2 Wald",
    organism = "human",
    databases = list("GO_BP"),
    direction = "up",
    pvalueCutoff = 1,
    qvalueCutoff = 1,
    topN = 15,
    geneIdType = "symbol",
    rankMetric = "stat",
    minGsSize = 3,
    maxGsSize = 500
  ), params_path, auto_unbox = TRUE, pretty = TRUE)

  rscript <- Sys.which("Rscript")
  if (!nzchar(rscript)) stop("Rscript is not available on PATH")
  script_path <- file.path(root, "src-tauri", "r", "rnaseq_enrichment_plot.R")
  output <- system2(rscript, c(shQuote(script_path), shQuote(params_path)),
                    stdout = TRUE, stderr = TRUE)
  status <- attr(output, "status")
  if (is.null(status)) status <- 0L
  if (status != 0L) stop(paste(output, collapse = "\n"))

  analysis_path <- file.path(output_dir, "analysis.json")
  terms_path <- file.path(output_dir, "terms.json")
  stopifnot(file.exists(analysis_path), file.exists(terms_path))
  analysis <- jsonlite::fromJSON(analysis_path, simplifyVector = FALSE)
  if (!isTRUE(as.numeric(analysis$pvalue_cutoff) == 1)) {
    stop("pvalue cutoff was not archived: ", paste(capture.output(str(analysis)), collapse = "\n"))
  }
  stopifnot(
    identical(as.integer(analysis$schema_version), 1L),
    identical(analysis$mode, "ora"),
    identical(analysis$comparison, "Case_vs_Control"),
    identical(analysis$comparison_method, "DESeq2 Wald"),
    identical(analysis$source_de_md5, unname(tools::md5sum(de_path))),
    identical(analysis$gene_id_type, "symbol"),
    length(analysis$mappings) >= 1L,
    !is.null(analysis$packages$clusterProfiler),
    !is.null(analysis$packages$org.Hs.eg.db),
    length(jsonlite::fromJSON(terms_path, simplifyVector = FALSE)) >= 0L
  )
  ora_background <- Filter(function(mapping) identical(mapping$context, "ora_tested_background"), analysis$mappings)
  if (length(ora_background) != 1L || as.integer(ora_background[[1]]$input_ids) != length(genes) - 3L) {
    stop("ORA universe did not retain tested genes with an NA adjusted P-value")
  }
  if (any(vapply(analysis$mappings, function(mapping) is.null(mapping$ambiguous_input_ids), logical(1)))) {
    stop("mapping provenance does not record ambiguous input ID counts")
  }

  duplicate_data <- utils::read.csv(de_path, check.names = FALSE, stringsAsFactors = FALSE)
  duplicate_path <- file.path(work, "DE_duplicate.csv")
  utils::write.csv(rbind(duplicate_data, duplicate_data[1, , drop = FALSE]),
                   duplicate_path, row.names = FALSE, quote = TRUE)
  duplicate_params_path <- file.path(work, "duplicate_params.json")
  duplicate_output_dir <- file.path(work, "duplicate_out")
  duplicate_config <- jsonlite::fromJSON(params_path, simplifyVector = FALSE)
  duplicate_config$deCsv <- duplicate_path
  duplicate_config$sourceDeCsv <- duplicate_path
  duplicate_config$outputDir <- duplicate_output_dir
  jsonlite::write_json(duplicate_config, duplicate_params_path, auto_unbox = TRUE, pretty = TRUE)
  duplicate_output <- system2(rscript, c(shQuote(script_path), shQuote(duplicate_params_path)),
                             stdout = TRUE, stderr = TRUE)
  duplicate_status <- attr(duplicate_output, "status")
  if (is.null(duplicate_status)) duplicate_status <- 0L
  if (duplicate_status == 0L || !any(grepl("contains duplicate gene IDs", duplicate_output, fixed = TRUE))) {
    stop("Duplicate gene IDs were not rejected before enrichment")
  }

  gsea_csv <- file.path(work, "DE_GSEA.csv")
  gsea_data <- utils::read.csv(de_path, check.names = FALSE)
  gsea_data$pvalue[1] <- NA_real_
  utils::write.csv(gsea_data, gsea_csv, row.names = FALSE, quote = TRUE)
  gsea_output_dir <- file.path(work, "gsea_out")
  gsea_params_path <- file.path(work, "gsea_params.json")
  jsonlite::write_json(list(
    task = "local_enrich",
    mode = "gsea",
    deCsv = gsea_csv,
    sourceDeCsv = gsea_csv,
    outputDir = gsea_output_dir,
    comparison = "Case_vs_Control",
    analysisMethod = "DESeq2 Wald",
    organism = "human",
    databases = list("GO_BP"),
    direction = "both",
    pvalueCutoff = 1,
    qvalueCutoff = 1,
    topN = 15,
    geneIdType = "symbol",
    rankMetric = "stat",
    minGsSize = 3,
    maxGsSize = 500
  ), gsea_params_path, auto_unbox = TRUE, pretty = TRUE)
  gsea_output <- system2(rscript, c(shQuote(script_path), shQuote(gsea_params_path)),
                         stdout = TRUE, stderr = TRUE)
  gsea_status <- attr(gsea_output, "status")
  if (is.null(gsea_status)) gsea_status <- 0L
  if (gsea_status != 0L) stop(paste(gsea_output, collapse = "\n"))
  gsea_analysis <- jsonlite::fromJSON(file.path(gsea_output_dir, "analysis.json"), simplifyVector = FALSE)
  gsea_mapping <- Filter(function(mapping) identical(mapping$context, "gsea_ranked_genes"), gsea_analysis$mappings)
  valid_ranked_rows <- sum(is.finite(gsea_data$pvalue) & gsea_data$pvalue >= 0 &
                             gsea_data$pvalue <= 1 & is.finite(gsea_data$log2FC))
  if (length(gsea_mapping) != 1L || as.integer(gsea_mapping[[1]]$input_ids) != valid_ranked_rows) {
    stop("GSEA signed-p ranking did not restrict its universe to finite p-values")
  }
  if (!identical(gsea_analysis$effective_rank_metric, "signed_p")) {
    stop("GSEA fallback metric was not recorded")
  }
  cat("RNA-seq local enrichment provenance contract passed\n")
}

run_test()

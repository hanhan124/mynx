required <- c("clusterProfiler", "org.Hs.eg.db", "AnnotationDbi")
missing <- required[!vapply(required, requireNamespace, logical(1), quietly = TRUE)]
if (length(missing)) {
  cat("SKIP: enrichment edge cases require ", paste(missing, collapse = ", "), "\n", sep = "")
  quit(save = "no", status = 0)
}

root <- normalizePath(getwd(), mustWork = TRUE)
work <- tempfile("mynx-enrichment-edgecases-")
dir.create(work)

org_db <- org.Hs.eg.db::org.Hs.eg.db
ens_map <- AnnotationDbi::select(org_db,
  keys = utils::head(AnnotationDbi::keys(org_db, keytype = "ENSEMBL"), 200L),
  keytype = "ENSEMBL", columns = "ENTREZID")
ens_counts <- table(ens_map$ENSEMBL)
ens_map <- ens_map[!is.na(ens_map$ENTREZID) &
                     ens_map$ENSEMBL %in% names(ens_counts[ens_counts == 1L]) &
                     !duplicated(ens_map$ENTREZID), , drop = FALSE]
ens_map <- utils::head(ens_map, 25L)
if (nrow(ens_map) < 20L) stop("Could not obtain enough Ensembl mappings for the edge case")
entrez_ids <- setdiff(AnnotationDbi::keys(org_db, keytype = "ENTREZID"), ens_map$ENTREZID)
entrez_ids <- utils::head(entrez_ids, 25L)
symbol_map <- AnnotationDbi::select(org_db,
  keys = utils::head(AnnotationDbi::keys(org_db, keytype = "SYMBOL"), 1000L),
  keytype = "SYMBOL", columns = "ENTREZID")
symbol_counts <- table(symbol_map$SYMBOL)
symbol_map <- symbol_map[!is.na(symbol_map$ENTREZID) &
                           symbol_map$SYMBOL %in% names(symbol_counts[symbol_counts == 1L]) &
                           !symbol_map$ENTREZID %in% c(entrez_ids, ens_map$ENTREZID) &
                           !grepl("^[0-9]+$", symbol_map$SYMBOL) &
                           !grepl("^ENS[A-Z]*G[0-9]+(?:\\.[0-9]+)?$", symbol_map$SYMBOL, ignore.case = TRUE) &
                           !duplicated(symbol_map$ENTREZID), , drop = FALSE]
symbol_map <- utils::head(symbol_map, 25L)
if (nrow(symbol_map) < 20L) stop("Could not obtain enough SYMBOL mappings for the edge case")

de_path <- file.path(work, "mixed_ids.csv")
de <- data.frame(
  gene = c(as.character(entrez_ids), as.character(ens_map$ENSEMBL), as.character(symbol_map$SYMBOL)),
  stat = seq_len(length(entrez_ids) + nrow(ens_map) + nrow(symbol_map)) - nrow(ens_map),
  pvalue = NA_real_,
  log2FC = NA_real_,
  regulation = c(rep("Up", 3L), rep("NS", length(entrez_ids) + nrow(ens_map) + nrow(symbol_map) - 3L)),
  stringsAsFactors = FALSE
)
utils::write.csv(de, de_path, row.names = FALSE)
params_path <- file.path(work, "params.json")
out_dir <- file.path(work, "out")
jsonlite::write_json(list(
  task = "local_enrich", mode = "gsea", deCsv = de_path, outputDir = out_dir,
  organism = "human", databases = list("GO_BP"), geneIdType = "auto",
  rankMetric = "stat", minGsSize = 3, maxGsSize = 500,
  pvalueCutoff = 1, qvalueCutoff = 1
), params_path, auto_unbox = TRUE, pretty = TRUE)

rscript <- Sys.which("Rscript")
if (!nzchar(rscript)) stop("Rscript is not available on PATH")
script_path <- file.path(root, "src-tauri", "r", "rnaseq_enrichment_plot.R")
output <- system2(rscript, c(shQuote(script_path), shQuote(params_path)), stdout = TRUE, stderr = TRUE)
status <- attr(output, "status")
if (is.null(status)) status <- 0L
if (status != 0L) stop(paste(output, collapse = "\n"))

analysis <- jsonlite::fromJSON(file.path(out_dir, "analysis.json"), simplifyVector = FALSE)
mapping <- Filter(function(x) identical(x$context, "gsea_ranked_genes"), analysis$mappings)
stopifnot(
  identical(analysis$effective_rank_metric, "stat"),
  length(mapping) == 3L,
  setequal(vapply(mapping, `[[`, character(1), "source_type"), c("ENTREZID", "ENSEMBL", "SYMBOL")),
  sum(vapply(mapping, function(x) as.integer(x$input_ids), integer(1))) == nrow(de),
  sum(vapply(mapping, function(x) as.integer(x$mapped_input_ids), integer(1))) >= 20L
)
cat("RNA-seq enrichment edge cases passed\n")
unlink(work, recursive = TRUE)

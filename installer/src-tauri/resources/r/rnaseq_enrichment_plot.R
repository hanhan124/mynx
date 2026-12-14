#!/usr/bin/env Rscript
# Mynx RNA-seq Enrichr Publication Plot Runner
# Usage: Rscript rnaseq_enrichment_plot.R <params.json>

if (.Platform$OS.type == "windows") {
  for (.loc in c("English_United States.utf8", "C.UTF-8", "Chinese (Simplified)_China.utf8")) {
    if (!is.na(suppressWarnings(tryCatch(Sys.setlocale("LC_CTYPE", .loc), error = function(e) NA)))) break
  }
}

suppressPackageStartupMessages({
  library(jsonlite)
  library(ggplot2)
  library(RColorBrewer)
  library(viridisLite)
})

args <- commandArgs(trailingOnly = TRUE)
if (length(args) < 1 || !nzchar(args[1])) {
  stop("Missing params.json argument")
}

raw_json <- paste(readLines(args[1], encoding = "UTF-8", warn = FALSE), collapse = "\n")
cfg <- jsonlite::fromJSON(raw_json, simplifyVector = FALSE)

nz <- function(x, fallback) {
  if (is.null(x) || (is.character(x) && !nzchar(x))) fallback else x
}

# =============================================================================
# Optional local offline clusterProfiler ORA / GSEA task branch
# =============================================================================
if (identical(nz(cfg$task, ""), "local_enrich")) {
  run_local_enrichment <- function(cfg) {
    org_pkg_map <- list(
      human = "org.Hs.eg.db",
      mouse = "org.Mm.eg.db",
      rat = "org.Rn.eg.db",
      fly = "org.Dm.eg.db",
      zebrafish = "org.Dr.eg.db",
      worm = "org.Ce.eg.db",
      yeast = "org.Sc.sgd.db"
    )
    kegg_org_map <- list(
      human = "hsa", mouse = "mmu", rat = "rno", fly = "dme",
      zebrafish = "dre", worm = "cel", yeast = "sce"
    )
    reactome_org_map <- list(
      human = "human", mouse = "mouse", rat = "rat", fly = "fly",
      zebrafish = "zebrafish", worm = "celegans", yeast = "yeast"
    )

    organism <- tolower(as.character(nz(cfg$organism, "human")))
    org_pkg <- org_pkg_map[[organism]]
    if (is.null(org_pkg)) stop("Unsupported organism for local enrichment: ", organism, call. = FALSE)
    kegg_code <- kegg_org_map[[organism]]
    reactome_org <- reactome_org_map[[organism]]

    req <- c("clusterProfiler", org_pkg)
    miss <- req[!vapply(req, requireNamespace, logical(1), quietly = TRUE)]
    if (length(miss) > 0L) {
      stop(
        sprintf(
          "Missing local enrichment R packages: %s. Install with: BiocManager::install(c(%s))",
          paste(miss, collapse = ", "),
          paste0('"', miss, '"', collapse = ", ")
        ),
        call. = FALSE
      )
    }

    suppressPackageStartupMessages({
      library(clusterProfiler)
      library(org_pkg, character.only = TRUE)
    })
    org_db <- get(org_pkg)

    de_csv <- as.character(nz(cfg$deCsv, ""))
    source_de_csv <- as.character(nz(cfg$sourceDeCsv, de_csv))
    out_dir <- as.character(nz(cfg$outputDir, "."))
    dir.create(out_dir, recursive = TRUE, showWarnings = FALSE)
    mode <- tolower(as.character(nz(cfg$mode, "ora")))
    if (!mode %in% c("ora", "gsea")) stop("mode must be ora or gsea", call. = FALSE)
    comparison <- as.character(nz(cfg$comparison, "Comparison"))
    analysis_method <- as.character(nz(cfg$analysisMethod, ""))
    if (grepl("exactTest|BCV", analysis_method, ignore.case = TRUE)) {
      message("[WARN] This comparison used a fixed-BCV, no-replicate model. Enrichment is exploratory and must not be interpreted as confirmatory evidence.")
    } else if (!nzchar(analysis_method)) {
      message("[WARN] The recorded DE method could not be verified for this result directory; interpret enrichment as exploratory.")
    }
    direction <- tolower(as.character(nz(cfg$direction, "up")))
    if (!direction %in% c("up", "down", "both")) stop("direction must be up, down, or both", call. = FALSE)
    dbs <- vapply(cfg$databases, as.character, character(1))
    if (length(dbs) == 0L) dbs <- c("GO_BP", "KEGG")
    invalid_dbs <- setdiff(dbs, c("GO_BP", "GO_MF", "GO_CC", "KEGG", "Reactome"))
    if (length(invalid_dbs)) stop("Unsupported enrichment database(s): ", paste(invalid_dbs, collapse = ", "), call. = FALSE)
    p_cut <- as.numeric(nz(cfg$pvalueCutoff, 0.05))
    q_cut <- as.numeric(nz(cfg$qvalueCutoff, 0.2))
    if (length(p_cut) != 1L || !is.finite(p_cut) || p_cut < 0 || p_cut > 1 ||
        length(q_cut) != 1L || !is.finite(q_cut) || q_cut < 0 || q_cut > 1) {
      stop("pvalueCutoff and qvalueCutoff must be finite values between 0 and 1", call. = FALSE)
    }
    top_n <- as.integer(nz(cfg$topN, 15))
    if (length(top_n) != 1L || is.na(top_n) || top_n < 1L) stop("topN must be a positive integer", call. = FALSE)
    id_type <- tolower(as.character(nz(cfg$geneIdType, "auto")))
    if (!id_type %in% c("auto", "symbol", "ensembl", "entrez")) {
      stop("geneIdType must be one of: auto, symbol, ensembl, entrez", call. = FALSE)
    }
    rank_metric <- tolower(as.character(nz(cfg$rankMetric, "stat")))
    if (!rank_metric %in% c("stat", "log2fc", "signed_p")) {
      stop("rankMetric must be stat, log2fc, or signed_p", call. = FALSE)
    }
    effective_rank_metric <- if (mode == "gsea") rank_metric else NULL
    collision_ids <- character()
    min_gs <- as.integer(nz(cfg$minGsSize, 15))
    max_gs <- as.integer(nz(cfg$maxGsSize, 500))
    if (length(min_gs) != 1L || is.na(min_gs) || min_gs < 3L ||
        length(max_gs) != 1L || is.na(max_gs) || max_gs <= min_gs) {
      stop("Gene set size bounds must be integers with 3 <= minGsSize < maxGsSize", call. = FALSE)
    }
    mapping_summary <- list()

    df <- utils::read.csv(de_csv, check.names = FALSE, stringsAsFactors = FALSE)
    if (!("gene" %in% colnames(df))) stop("DE CSV missing 'gene' column", call. = FALSE)
    gene_ids <- trimws(as.character(df$gene))
    df$gene <- gene_ids
    usable_gene_ids <- gene_ids[!is.na(gene_ids) & nzchar(gene_ids)]
    duplicate_gene_ids <- unique(usable_gene_ids[duplicated(usable_gene_ids)])
    if (length(duplicate_gene_ids)) {
      stop("DE CSV contains duplicate gene IDs; resolve duplicates before enrichment (e.g. ",
           paste(utils::head(duplicate_gene_ids, 5L), collapse = ", "), ")", call. = FALSE)
    }
    if (!("log2FC" %in% colnames(df)) && "log2FoldChange" %in% colnames(df)) {
      df$log2FC <- df$log2FoldChange
    }

    map_to_entrez <- function(ids, context, source_override = NULL) {
      ids <- unique(trimws(as.character(ids)))
      ids <- ids[!is.na(ids) & nzchar(ids)]
      if (length(ids) == 0L) {
        mapping_summary[[length(mapping_summary) + 1L]] <<- list(
          context = context, input_ids = 0L, mapped_input_ids = 0L,
          unique_entrez_ids = 0L, ambiguous_input_ids = 0L, source_type = id_type
        )
        return(data.frame(InputID = character(), ENTREZID = character()))
      }
      looks_ens <- grepl("^ENS[A-Z]*G[0-9]+(?:\\.[0-9]+)?$", ids, ignore.case = TRUE)
      looks_ent <- grepl("^[0-9]+$", ids)
      mapping_type <- if (is.null(source_override)) id_type else source_override
      if (mapping_type == "auto") {
        groups <- list(ensembl = ids[looks_ens], entrez = ids[looks_ent],
                       symbol = ids[!looks_ens & !looks_ent])
        groups <- groups[lengths(groups) > 0L]
        if (length(groups) > 1L) {
          message("[INFO] Mixed gene ID types detected; mapping Ensembl, Entrez, and SYMBOL IDs separately")
          by_type <- lapply(names(groups), function(type) map_to_entrez(groups[[type]], context, type))
          return(do.call(rbind, by_type))
        }
      }
      if (mapping_type == "entrez" || (mapping_type == "auto" && mean(looks_ent) >= 0.6)) {
        mapping_summary[[length(mapping_summary) + 1L]] <<- list(
          context = context, input_ids = length(ids), mapped_input_ids = length(ids),
          unique_entrez_ids = length(ids), ambiguous_input_ids = 0L, source_type = "ENTREZID"
        )
        return(data.frame(InputID = ids, ENTREZID = ids, stringsAsFactors = FALSE))
      }
      from_type <- if (mapping_type == "ensembl" || (mapping_type == "auto" && mean(looks_ens) >= 0.4)) "ENSEMBL" else "SYMBOL"
      lookup <- if (from_type == "ENSEMBL") sub("\\..*$", "", ids) else ids
      mapped <- tryCatch(
        clusterProfiler::bitr(lookup, fromType = from_type, toType = "ENTREZID", OrgDb = org_db),
        error = function(e) {
          message("[WARN] ID mapping failed: ", conditionMessage(e))
          NULL
        }
      )
      if (is.null(mapped) || nrow(mapped) == 0L) {
        mapping_summary[[length(mapping_summary) + 1L]] <<- list(
          context = context, input_ids = length(ids), mapped_input_ids = 0L, unique_entrez_ids = 0L,
          ambiguous_input_ids = 0L, source_type = from_type
        )
        return(data.frame(InputID = character(), ENTREZID = character()))
      }
      lookup_map <- data.frame(lookup = lookup, InputID = ids, stringsAsFactors = FALSE)
      mapped <- merge(mapped, lookup_map, by.x = from_type, by.y = "lookup", all = FALSE)
      mapped <- mapped[!is.na(mapped$InputID) & !is.na(mapped$ENTREZID), c("InputID", "ENTREZID"), drop = FALSE]
      entrez_per_input <- tapply(mapped$ENTREZID, mapped$InputID, function(values) length(unique(values)))
      ambiguous_ids <- names(entrez_per_input)[entrez_per_input > 1L]
      if (length(ambiguous_ids)) {
        message(sprintf("[WARN] Excluding %d ambiguous input IDs with multiple Entrez mappings in %s (e.g. %s)",
                        length(ambiguous_ids), context,
                        paste(utils::head(ambiguous_ids, 5L), collapse = ", ")))
        mapped <- mapped[!mapped$InputID %in% ambiguous_ids, , drop = FALSE]
      }
      mapped_ids <- length(unique(mapped$InputID))
      mapping_summary[[length(mapping_summary) + 1L]] <<- list(
        context = context, input_ids = length(ids), mapped_input_ids = mapped_ids,
        unique_entrez_ids = length(unique(mapped$ENTREZID)), ambiguous_input_ids = length(ambiguous_ids),
        source_type = from_type
      )
      message(sprintf("[INFO] Mapped %d / %d input genes (%s -> ENTREZID; %.1f%%; %d unique Entrez IDs)",
                      mapped_ids, length(ids), from_type,
                      100 * mapped_ids / max(1, length(ids)), length(unique(mapped$ENTREZID))))
      if (length(ambiguous_ids)) {
        message(sprintf("[INFO] Excluded %d ambiguous input IDs from this enrichment universe/ranking", length(ambiguous_ids)))
      }
      mapped
    }

    all_terms <- list()
    push_terms <- function(tbl, db_name, dir_label) {
      if (is.null(tbl) || nrow(tbl) == 0L) return(invisible(NULL))
      utils::write.csv(tbl, file.path(out_dir, sprintf("%s_%s_%s.csv", mode, db_name, dir_label)), row.names = FALSE, fileEncoding = "UTF-8")
      for (i in seq_len(nrow(tbl))) {
        row <- tbl[i, , drop = FALSE]
        raw_genes <- if ("geneID" %in% colnames(row)) as.character(row$geneID)
                     else if ("core_enrichment" %in% colnames(row)) as.character(row$core_enrichment)
                     else ""
        gvec <- if (nzchar(raw_genes)) strsplit(raw_genes, "/")[[1]] else character(0)
        all_terms[[length(all_terms) + 1L]] <<- list(
          database = db_name,
          id = as.character(nz(row$ID, "")),
          description = as.character(nz(row$Description, "")),
          geneRatio = if ("GeneRatio" %in% colnames(row)) as.character(row$GeneRatio) else sprintf("%d", length(gvec)),
          pvalue = as.numeric(nz(row$pvalue, 1)),
          padj = as.numeric(nz(row$p.adjust, 1)),
          count = as.integer(if ("Count" %in% colnames(row)) row$Count else length(gvec)),
          nes = if ("NES" %in% colnames(row) && is.finite(row$NES)) as.numeric(row$NES) else NULL,
          direction = if ("NES" %in% colnames(row) && is.finite(row$NES)) {
            if (row$NES >= 0) "Up" else "Down"
          } else dir_label,
          genes = as.list(gvec)
        )
      }
    }

    if (mode == "ora") {
      message(sprintf("[INFO] Local ORA (%s | %s | dir=%s)", comparison, organism, direction))
      universe_column <- if ("pvalue" %in% colnames(df)) "pvalue"
                         else if ("padj" %in% colnames(df)) "padj"
                         else if ("stat" %in% colnames(df)) "stat"
                         else NULL
      if (is.null(universe_column)) {
        stop("ORA requires a finite test result column (pvalue, padj, or stat) to define the tested-gene universe", call. = FALSE)
      }
      tested_values <- suppressWarnings(as.numeric(df[[universe_column]]))
      tested_mask <- is.finite(tested_values)
      if (universe_column %in% c("pvalue", "padj")) {
        tested_mask <- tested_mask & tested_values >= 0 & tested_values <= 1
      }
      reg_low <- tolower(as.character(df$regulation))
      sel_mask <- if (direction == "up") !is.na(reg_low) & reg_low == "up"
                  else if (direction == "down") !is.na(reg_low) & reg_low == "down"
                  else !is.na(reg_low) & (reg_low %in% c("up", "down"))
      sel_mask <- sel_mask & tested_mask & !is.na(df$gene) & nzchar(df$gene)
      deg_genes <- unique(df$gene[sel_mask])
      if (length(deg_genes) < 3L) {
        stop(sprintf("Only %d DEGs in direction '%s'; need at least 3 genes for ORA", length(deg_genes), direction), call. = FALSE)
      }
      entrez_df <- map_to_entrez(deg_genes, "ora_selected_genes")
      if (nrow(entrez_df) < 3L) stop("Too few genes mapped to Entrez IDs for ORA", call. = FALSE)
      entrez_ids <- unique(entrez_df$ENTREZID)
      if (length(entrez_ids) < 3L) stop("Too few unique Entrez IDs after duplicate resolution for ORA", call. = FALSE)
      tested_background <- df$gene[tested_mask]
      univ_df <- map_to_entrez(tested_background, "ora_tested_background")
      universe <- unique(univ_df$ENTREZID)
      if (length(universe) == 0L) {
        stop("No tested genes could be mapped for the ORA background; refusing to use the database default universe", call. = FALSE)
      }
      tested_ids <- unique(trimws(as.character(tested_background)))
      tested_ids <- tested_ids[!is.na(tested_ids) & nzchar(tested_ids)]
      mapped_background_ids <- length(unique(univ_df$InputID))
      message(sprintf("[INFO] ORA background: %d / %d tested IDs mapped (%.1f%%); %d unique Entrez IDs",
                      mapped_background_ids, length(tested_ids),
                      100 * mapped_background_ids / max(1, length(tested_ids)), length(universe)))
      dir_label <- if (direction == "up") "Up" else if (direction == "down") "Down" else "Up+Down"

      for (db in dbs) {
        message("  Running ORA: ", db)
        if (db %in% c("GO_BP", "GO_MF", "GO_CC")) {
          ont <- sub("^GO_", "", db)
          res <- tryCatch(
            clusterProfiler::enrichGO(entrez_ids, universe = universe, OrgDb = org_db, ont = ont,
                                      minGSSize = min_gs, maxGSSize = max_gs,
                                      pvalueCutoff = p_cut, qvalueCutoff = q_cut, readable = TRUE),
            error = function(e) { message("  [WARN] ", db, " failed: ", conditionMessage(e)); NULL }
          )
          if (!is.null(res)) push_terms(as.data.frame(res), db, dir_label)
        } else if (db == "KEGG") {
          res <- tryCatch(
            clusterProfiler::enrichKEGG(entrez_ids, universe = universe, organism = kegg_code,
                                        minGSSize = min_gs, maxGSSize = max_gs,
                                        pvalueCutoff = p_cut, qvalueCutoff = q_cut),
            error = function(e) { message("  [WARN] KEGG failed: ", conditionMessage(e)); NULL }
          )
          if (!is.null(res) && nrow(as.data.frame(res)) > 0L) {
            res <- tryCatch(clusterProfiler::setReadable(res, OrgDb = org_db, keyType = "ENTREZID"), error = function(e) res)
            push_terms(as.data.frame(res), "KEGG", dir_label)
          }
        } else if (db == "Reactome") {
          if (!requireNamespace("ReactomePA", quietly = TRUE)) {
            message("  [WARN] ReactomePA not installed; skipping Reactome")
          } else {
            res <- tryCatch(
              ReactomePA::enrichPathway(entrez_ids, universe = universe, organism = reactome_org,
                                        minGSSize = min_gs, maxGSSize = max_gs,
                                        pvalueCutoff = p_cut, qvalueCutoff = q_cut, readable = TRUE),
              error = function(e) { message("  [WARN] Reactome failed: ", conditionMessage(e)); NULL }
            )
            if (!is.null(res)) push_terms(as.data.frame(res), "Reactome", dir_label)
          }
        }
      }
    } else {
      message(sprintf("[INFO] Local GSEA (%s | %s | metric=%s | gs=%d..%d)", comparison, organism, rank_metric, min_gs, max_gs))
      if (rank_metric == "stat") {
        stat_values <- if ("stat" %in% colnames(df)) suppressWarnings(as.numeric(df$stat)) else rep(NA_real_, nrow(df))
        has_stat <- mean(is.finite(stat_values)) > 0.5
        effective_rank_metric <- if (has_stat) "stat" else "signed_p"
      }
      if (effective_rank_metric != rank_metric) {
        message("[WARN] No finite test statistics are available; using signed -log10(pvalue) for GSEA ranking")
      }
      if (effective_rank_metric == "log2fc") {
        clean <- df[is.finite(suppressWarnings(as.numeric(df$log2FC))), , drop = FALSE]
        clean$rank_metric <- as.numeric(clean$log2FC)
      } else if (effective_rank_metric == "stat") {
        clean <- df[is.finite(stat_values), , drop = FALSE]
        clean$rank_metric <- stat_values[is.finite(stat_values)]
        if (grepl("edger", analysis_method, ignore.case = TRUE) &&
            !grepl("exactTest|BCV", analysis_method, ignore.case = TRUE)) {
          message("[INFO] edgeR QL uses signed sqrt(F) as the directional ranking score; it is not a Wald/t statistic.")
        }
      } else {
        if (!all(c("log2FC", "pvalue") %in% colnames(df))) {
          stop("signed_p GSEA ranking requires both log2FC and pvalue columns", call. = FALSE)
        }
        lfc <- suppressWarnings(as.numeric(df$log2FC))
        pvalue <- suppressWarnings(as.numeric(df$pvalue))
        valid <- is.finite(lfc) & is.finite(pvalue) & pvalue >= 0 & pvalue <= 1
        clean <- df[valid, , drop = FALSE]
        clean$rank_metric <- sign(lfc[valid]) * (-log10(pmax(pvalue[valid], 1e-300)))
      }
      clean <- clean[is.finite(clean$rank_metric), , drop = FALSE]
      entrez_df <- map_to_entrez(clean$gene, "gsea_ranked_genes")
      if (nrow(entrez_df) < 20L) stop("Too few genes mapped to Entrez IDs for GSEA", call. = FALSE)
      merged <- merge(clean[, c("gene", "rank_metric")], entrez_df, by.x = "gene", by.y = "InputID")
      collision_counts <- table(merged$ENTREZID)
      collision_ids <- names(collision_counts[collision_counts > 1L])
      if (length(collision_ids)) {
        message(sprintf("[WARN] Excluded %d Entrez IDs receiving multiple input genes from the GSEA ranking", length(collision_ids)))
        merged <- merged[!merged$ENTREZID %in% collision_ids, , drop = FALSE]
      }
      if (nrow(merged) < 20L) stop("Too few unique, unambiguous Entrez IDs for GSEA ranking", call. = FALSE)
      merged <- merged[order(-merged$rank_metric), , drop = FALSE]
      gene_list <- merged$rank_metric
      names(gene_list) <- merged$ENTREZID

      gsea_objs <- list()
      for (db in dbs) {
        message("  Running GSEA: ", db)
        if (db %in% c("GO_BP", "GO_MF", "GO_CC")) {
          ont <- sub("^GO_", "", db)
          res <- tryCatch(
            clusterProfiler::gseGO(gene_list, OrgDb = org_db, ont = ont,
                                   minGSSize = min_gs, maxGSSize = max_gs,
                                   pvalueCutoff = p_cut, readable = TRUE, eps = 1e-50),
            error = function(e) { message("  [WARN] GSEA ", db, " failed: ", conditionMessage(e)); NULL }
          )
          if (!is.null(res) && nrow(as.data.frame(res)) > 0L) {
            push_terms(as.data.frame(res), db, "GSEA")
            gsea_objs[[db]] <- res
          }
        } else if (db == "KEGG") {
          res <- tryCatch(
            clusterProfiler::gseKEGG(gene_list, organism = kegg_code,
                                     minGSSize = min_gs, maxGSSize = max_gs,
                                     pvalueCutoff = p_cut, eps = 1e-50),
            error = function(e) { message("  [WARN] GSEA KEGG failed: ", conditionMessage(e)); NULL }
          )
          if (!is.null(res) && nrow(as.data.frame(res)) > 0L) {
            res <- tryCatch(clusterProfiler::setReadable(res, OrgDb = org_db, keyType = "ENTREZID"), error = function(e) res)
            push_terms(as.data.frame(res), "KEGG", "GSEA")
            gsea_objs[["KEGG"]] <- res
          }
        } else if (db == "Reactome") {
          if (!requireNamespace("ReactomePA", quietly = TRUE)) {
            message("  [WARN] ReactomePA not installed; skipping Reactome GSEA")
          } else {
            res <- tryCatch(
              ReactomePA::gsePathway(gene_list, organism = reactome_org,
                                     minGSSize = min_gs, maxGSSize = max_gs,
                                     pvalueCutoff = p_cut, readable = TRUE, eps = 1e-50),
              error = function(e) { message("  [WARN] GSEA Reactome failed: ", conditionMessage(e)); NULL }
            )
            if (!is.null(res) && nrow(as.data.frame(res)) > 0L) {
              push_terms(as.data.frame(res), "Reactome", "GSEA")
              gsea_objs[["Reactome"]] <- res
            }
          }
        }
      }

      if (length(gsea_objs) > 0L && requireNamespace("enrichplot", quietly = TRUE)) {
        for (db in names(gsea_objs)) {
          obj <- gsea_objs[[db]]
          odf <- as.data.frame(obj)
          top_ids <- head(odf$ID[order(odf$p.adjust)], 3L)
          for (gid in top_ids) {
            tryCatch({
              desc <- odf$Description[match(gid, odf$ID)]
              f <- file.path(out_dir, sprintf("gsea_curve_%s_%s.png", db, gsub("[^A-Za-z0-9_-]", "_", gid)))
              grDevices::png(f, width = 7.5, height = 5.2, units = "in", res = 300)
              tryCatch(print(enrichplot::gseaplot2(obj, geneSetID = gid, title = substr(desc, 1, 64), pvalue_table = FALSE)),
                       finally = grDevices::dev.off())
            }, error = function(e) message("  [WARN] gseaplot2 failed: ", conditionMessage(e)))
          }
        }
      }
    }

    # Write structured terms.json for the Svelte frontend
    jsonlite::write_json(all_terms, file.path(out_dir, "terms.json"), auto_unbox = TRUE, pretty = TRUE)

    package_names <- c("clusterProfiler", org_pkg, "AnnotationDbi", "ReactomePA", "enrichplot")
    package_versions <- lapply(package_names, function(package_name) {
      if (requireNamespace(package_name, quietly = TRUE)) as.character(utils::packageVersion(package_name)) else NULL
    })
    names(package_versions) <- package_names
    annotation_metadata <- tryCatch(
      stats::setNames(as.list(AnnotationDbi::metadata(org_db)$value),
                      AnnotationDbi::metadata(org_db)$name),
      error = function(e) NULL
    )
    input_md5 <- if (file.exists(source_de_csv)) unname(tools::md5sum(source_de_csv)) else NA_character_
    analysis_record <- list(
      schema_version = 1L,
      task = "local_enrichment",
      mode = mode,
      comparison = comparison,
      comparison_method = analysis_method,
      organism = organism,
      databases = as.list(dbs),
      direction = direction,
      pvalue_cutoff = p_cut,
      qvalue_cutoff = q_cut,
      qvalue_cutoff_applied = if (mode == "ora") q_cut else NULL,
      p_adjust_method = "BH",
      top_n = top_n,
      gene_id_type = id_type,
      rank_metric = rank_metric,
      effective_rank_metric = effective_rank_metric,
      gsea_entrez_collisions_excluded = length(collision_ids),
      min_gene_set_size = min_gs,
      max_gene_set_size = max_gs,
      source_de_csv = source_de_csv,
      source_de_md5 = input_md5,
      mappings = mapping_summary,
      packages = package_versions,
      annotation_metadata = annotation_metadata,
      analysis_date_utc = format(Sys.time(), tz = "UTC", usetz = TRUE),
      session_info = capture.output(utils::sessionInfo())
    )
    jsonlite::write_json(analysis_record, file.path(out_dir, "analysis.json"),
                         auto_unbox = TRUE, pretty = TRUE, null = "null", na = "null")

    # Render summary dotplot when terms exist
    if (length(all_terms) > 0L) {
      plot_df <- do.call(rbind, lapply(all_terms, function(x) {
        data.frame(
          database = x$database,
          description = substr(x$description, 1, 58),
          padj = x$padj,
          count = x$count,
          nes = if (is.null(x$nes)) NA_real_ else x$nes,
          direction = x$direction,
          stringsAsFactors = FALSE
        )
      }))
      plot_df <- plot_df[order(plot_df$padj), , drop = FALSE]
      plot_df <- utils::head(plot_df, top_n)
      plot_df$neg_log10_padj <- -log10(pmax(plot_df$padj, 1e-300))
      plot_df$label <- sprintf("[%s] %s", plot_df$database, plot_df$description)
      plot_df$label <- factor(plot_df$label, levels = rev(unique(plot_df$label)))

      p <- if (mode == "gsea") {
        ggplot2::ggplot(plot_df, ggplot2::aes(x = nes, y = label, color = nes, size = neg_log10_padj)) +
          ggplot2::geom_vline(xintercept = 0, linetype = "dashed", color = "grey55") +
          ggplot2::geom_point(alpha = 0.9) +
          ggplot2::scale_color_gradient2(low = "#3C78B4", mid = "#F3F4F6", high = "#C73E3A", midpoint = 0, name = "NES") +
          ggplot2::scale_size_continuous(range = c(2.5, 6.5), name = "-log10(padj)") +
          ggplot2::labs(title = sprintf("GSEA: %s", comparison), x = "Normalized Enrichment Score (NES)", y = NULL) +
          ggplot2::theme_bw(base_size = 10)
      } else {
        ggplot2::ggplot(plot_df, ggplot2::aes(x = neg_log10_padj, y = label, color = database, size = count)) +
          ggplot2::geom_point(alpha = 0.9) +
          ggplot2::scale_size_continuous(range = c(2.5, 6.5), name = "Count") +
          ggplot2::labs(title = sprintf("ORA (%s): %s", direction, comparison), x = "-log10(adjusted P)", y = NULL, color = "Database") +
          ggplot2::theme_bw(base_size = 10)
      }
      f_png <- file.path(out_dir, sprintf("local_%s_summary.png", mode))
      grDevices::png(f_png, width = 8.5, height = max(4.2, 1.6 + nrow(plot_df) * 0.28), units = "in", res = 300)
      tryCatch(print(p), finally = grDevices::dev.off())
    }
    message(sprintf("[INFO] Local %s completed: %d significant terms", toupper(mode), length(all_terms)))
  }

  run_local_enrichment(cfg)
  quit(save = "no", status = 0)
}

wrap_label <- function(x, width = 46L) {
  vapply(as.character(x), function(s) {
    paste(strwrap(s, width = width), collapse = "\n")
  }, character(1))
}

shorten_library <- function(lib) {
  sub("_[0-9]{4}.*$", "", lib)
}

resolve_palette <- function(name, n = 256L) {
  pal <- tolower(nz(name, "viridis"))
  if (pal %in% c("viridis", "magma", "inferno", "plasma", "cividis", "rocket", "mako", "turbo")) {
    return(viridisLite::viridis(n, option = pal))
  }
  brewer_map <- c(
    "ylorrd" = "YlOrRd",
    "ylgnbu" = "YlGnBu",
    "rdbu" = "RdBu",
    "rdylbu" = "RdYlBu",
    "spectral" = "Spectral",
    "puor" = "PuOr",
    "blues" = "Blues",
    "reds" = "Reds"
  )
  bname <- brewer_map[pal]
  if (!is.na(bname)) {
    max_n <- RColorBrewer::brewer.pal.info[bname, "maxcolors"]
    cols <- RColorBrewer::brewer.pal(max_n, bname)
    if (pal %in% c("rdbu", "rdylbu", "spectral", "puor")) cols <- rev(cols)
    return(grDevices::colorRampPalette(cols)(n))
  }
  viridisLite::viridis(n, option = "viridis")
}

# Flatten cluster + term JSON into a tidy data.frame
clusters_raw <- cfg$clusters
if (is.null(clusters_raw) || length(clusters_raw) == 0L) {
  stop("No enrichment clusters supplied")
}

rows_list <- list()
idx <- 0L
cluster_levels <- character(0)

for (cl in clusters_raw) {
  cname <- as.character(nz(cl$clusterName, "Cluster"))
  in_count <- as.numeric(nz(cl$inputGeneCount, 0))
  cl_label <- if (in_count > 0) sprintf("%s\n(n=%d)", cname, as.integer(in_count)) else cname
  if (!(cl_label %in% cluster_levels)) cluster_levels <- c(cluster_levels, cl_label)
  terms <- cl$terms
  if (is.null(terms) || length(terms) == 0L) next
  for (tm in terms) {
    idx <- idx + 1L
    ov <- vapply(tm$overlapGenes, as.character, character(1))
    rows_list[[idx]] <- data.frame(
      cluster = cl_label,
      clusterRaw = cname,
      library = as.character(nz(tm$library, "")),
      rank = as.integer(nz(tm$rank, idx)),
      term = as.character(nz(tm$termName, "")),
      pValue = as.numeric(nz(tm$pValue, 1)),
      adjustedPValue = as.numeric(nz(tm$adjustedPValue, 1)),
      oddsRatio = as.numeric(nz(tm$oddsRatio, 0)),
      oddsInf = isTRUE(tm$oddsRatioInfinite),
      combinedScore = as.numeric(nz(tm$combinedScore, 0)),
      combinedInf = isTRUE(tm$combinedScoreInfinite),
      overlapCount = as.integer(nz(tm$overlapCount, length(ov))),
      geneRatio = as.numeric(nz(tm$geneRatio, if (in_count > 0) length(ov) / in_count else 0)),
      overlapGenes = paste(ov, collapse = ";"),
      stringsAsFactors = FALSE
    )
  }
}

if (length(rows_list) == 0L) {
  stop("No enriched terms available to plot")
}

df <- do.call(rbind, rows_list)
df$cluster <- factor(df$cluster, levels = cluster_levels)

lib_filter <- nz(cfg$libraryFilter, "")
if (nzchar(lib_filter)) {
  df <- df[df$library == lib_filter, , drop = FALSE]
}
if (nrow(df) == 0L) {
  stop("No terms remain after library filter")
}

# Handle Inf caps gracefully cleanly using 1.15x max finite value
fin_odds <- df$oddsRatio[!df$oddsInf & is.finite(df$oddsRatio)]
cap_odds <- if (length(fin_odds) > 0L) max(fin_odds) * 1.15 else 100
df$oddsPlot <- ifelse(df$oddsInf, cap_odds, df$oddsRatio)

fin_cs <- df$combinedScore[!df$combinedInf & is.finite(df$combinedScore)]
cap_cs <- if (length(fin_cs) > 0L) max(fin_cs) * 1.15 else 100
df$combinedPlot <- ifelse(df$combinedInf, cap_cs, df$combinedScore)

df$negLog10Padj <- -log10(pmax(df$adjustedPValue, 1e-300))
df$negLog10Pval <- -log10(pmax(df$pValue, 1e-300))

metric <- nz(cfg$metric, "neg_log10_padj")
metric_label <- switch(
  metric,
  "combined_score" = "Combined Score",
  "neg_log10_padj" = "-log10(Adj. P-value)",
  "neg_log10_pval" = "-log10(P-value)",
  "odds_ratio" = "Odds Ratio",
  "gene_ratio" = "Gene Ratio",
  "overlap_count" = "Gene Count",
  "-log10(Adj. P-value)"
)
df$metricVal <- switch(
  metric,
  "combined_score" = df$combinedPlot,
  "neg_log10_padj" = df$negLog10Padj,
  "neg_log10_pval" = df$negLog10Pval,
  "odds_ratio" = df$oddsPlot,
  "gene_ratio" = df$geneRatio,
  "overlap_count" = as.numeric(df$overlapCount),
  df$negLog10Padj
)

padj_cut <- as.numeric(nz(cfg$padjCutoff, 0.05))
top_n <- max(1L, as.integer(nz(cfg$topN, 10L)))
plot_kind <- nz(cfg$plotKind, "compare_dotplot")
font_family <- nz(cfg$fontFamily, "sans")
if (tolower(font_family) == "arial") font_family <- "sans"
base_size <- as.numeric(nz(cfg$baseSize, 9))
palette_cols <- resolve_palette(cfg$palette, 256L)

# Pick top terms per cluster
multi_lib <- length(unique(df$library)) > 1L
df$termDisplay <- if (multi_lib) {
  paste0("[", shorten_library(df$library), "] ", df$term)
} else {
  df$term
}
df$termWrapped <- wrap_label(df$termDisplay, 46L)

pick_top_per_cluster <- function(data, n_per_cluster) {
  sig <- data[!is.na(data$adjustedPValue) & data$adjustedPValue <= padj_cut, , drop = FALSE]
  use_fallback <- nrow(sig) == 0L
  pool <- if (use_fallback) data else sig
  selected <- list()
  for (cl in levels(pool$cluster)) {
    sub <- pool[pool$cluster == cl, , drop = FALSE]
    if (nrow(sub) == 0L) next
    sub <- sub[order(sub$adjustedPValue, -sub$metricVal, sub$rank), , drop = FALSE]
    selected[[cl]] <- utils::head(sub, n_per_cluster)
  }
  out <- do.call(rbind, selected)
  list(data = out, fallback = use_fallback)
}

picked <- pick_top_per_cluster(df, top_n)
sub_df <- picked$data
if (is.null(sub_df) || nrow(sub_df) == 0L) {
  stop("No terms selected after top-N filtering")
}

# For compare_dotplot & heatmap: expand to full union of selected terms across all clusters
# so clusters where a term is non-top-N still appear if enriched in another cluster!
selected_keys <- unique(paste(sub_df$library, sub_df$term, sep = "||"))
df$key <- paste(df$library, df$term, sep = "||")
cmp_df <- df[df$key %in% selected_keys, , drop = FALSE]

# Sort union terms by cluster prominence then metric so diagonal block structure emerges
term_stats <- aggregate(
  cbind(metricVal, negLog10Padj) ~ termWrapped,
  data = cmp_df,
  FUN = function(x) max(x, na.rm = TRUE)
)
first_cl <- vapply(term_stats$termWrapped, function(tw) {
  sub <- cmp_df[cmp_df$termWrapped == tw, , drop = FALSE]
  best <- sub[which.max(sub$metricVal), , drop = FALSE]
  match(as.character(best$cluster[1]), cluster_levels)
}, integer(1))
term_stats$firstCl <- first_cl
term_stats <- term_stats[order(-term_stats$firstCl, term_stats$metricVal), , drop = FALSE]
term_levels <- term_stats$termWrapped
cmp_df$termWrapped <- factor(cmp_df$termWrapped, levels = term_levels)

title_txt <- nz(cfg$title, "Enrichr Functional Enrichment")
sub_txt <- cfg$subtitle
if (is.null(sub_txt) || !nzchar(sub_txt)) {
  sub_txt <- if (picked$fallback) {
    sprintf("Showing top %d terms per cluster (none passed adj. P <= %g)", top_n, padj_cut)
  } else {
    sprintf("Top %d terms/cluster (adj. P <= %g)", top_n, padj_cut)
  }
}

pub_theme <- ggplot2::theme_bw(base_size = base_size, base_family = font_family) +
  ggplot2::theme(
    plot.title = ggplot2::element_text(face = "bold", size = base_size * 1.25, color = "black"),
    plot.subtitle = ggplot2::element_text(size = base_size * 0.92, color = "#333333"),
    axis.text = ggplot2::element_text(color = "black", size = base_size * 0.92),
    axis.title = ggplot2::element_text(color = "black", size = base_size),
    strip.background = ggplot2::element_rect(fill = "#F3F4F6", color = "#CBD5E1"),
    strip.text = ggplot2::element_text(face = "bold", color = "black", size = base_size * 0.95),
    panel.grid.minor = ggplot2::element_blank(),
    panel.grid.major = ggplot2::element_line(color = "#E5E7EB", linewidth = 0.3),
    legend.title = ggplot2::element_text(size = base_size * 0.9, face = "bold"),
    legend.text = ggplot2::element_text(size = base_size * 0.85)
  )

p <- NULL
if (plot_kind == "compare_dotplot") {
  cmp_df$sigFlag <- cmp_df$adjustedPValue <= padj_cut
  p <- ggplot2::ggplot(
    cmp_df,
    ggplot2::aes(x = cluster, y = termWrapped, size = geneRatio, fill = metricVal)
  ) +
    ggplot2::geom_point(shape = 21, color = "#1e293b", stroke = 0.35, alpha = 0.94) +
    ggplot2::scale_fill_gradientn(colors = palette_cols, name = metric_label) +
    ggplot2::scale_size_continuous(range = c(2.4, 7.6), name = "Gene Ratio") +
    ggplot2::labs(title = title_txt, subtitle = sub_txt, x = NULL, y = NULL) +
    pub_theme +
    ggplot2::theme(axis.text.x = ggplot2::element_text(angle = 25, hjust = 1))
} else if (plot_kind == "barplot") {
  sub_df$uid <- make.unique(paste0(as.character(sub_df$cluster), "___", sub_df$termWrapped))
  sub_df <- sub_df[order(sub_df$cluster, sub_df$metricVal), , drop = FALSE]
  sub_df$uid <- factor(sub_df$uid, levels = unique(sub_df$uid))
  lab_map <- stats::setNames(as.character(sub_df$termWrapped), as.character(sub_df$uid))
  p <- ggplot2::ggplot(sub_df, ggplot2::aes(x = metricVal, y = uid, fill = negLog10Padj)) +
    ggplot2::geom_col(width = 0.72) +
    ggplot2::geom_text(
      ggplot2::aes(label = overlapCount),
      hjust = -0.25,
      size = base_size * 0.28,
      color = "black"
    ) +
    ggplot2::facet_wrap(~ cluster, scales = "free_y", ncol = min(2L, length(cluster_levels))) +
    ggplot2::scale_y_discrete(labels = lab_map) +
    ggplot2::scale_fill_gradientn(colors = palette_cols, name = "-log10(Adj. P)") +
    ggplot2::scale_x_continuous(expand = ggplot2::expansion(mult = c(0, 0.14))) +
    ggplot2::labs(title = title_txt, subtitle = sub_txt, x = metric_label, y = NULL) +
    pub_theme
} else if (plot_kind == "dotplot") {
  sub_df$uid <- paste0(as.character(sub_df$cluster), "___", sub_df$termWrapped)
  sub_df <- sub_df[order(sub_df$cluster, sub_df$metricVal), , drop = FALSE]
  sub_df$uid <- factor(sub_df$uid, levels = unique(sub_df$uid))
  lab_map <- stats::setNames(as.character(sub_df$termWrapped), as.character(sub_df$uid))
  p <- ggplot2::ggplot(
    sub_df,
    ggplot2::aes(x = metricVal, y = uid, size = overlapCount, fill = negLog10Padj)
  ) +
    ggplot2::geom_segment(
      ggplot2::aes(x = 0, xend = metricVal, y = uid, yend = uid),
      color = "#CBD5E1",
      linewidth = 0.5,
      inherit.aes = FALSE
    ) +
    ggplot2::geom_point(shape = 21, color = "#1e293b", stroke = 0.35, alpha = 0.94) +
    ggplot2::facet_wrap(~ cluster, scales = "free_y", ncol = min(2L, length(cluster_levels))) +
    ggplot2::scale_y_discrete(labels = lab_map) +
    ggplot2::scale_fill_gradientn(colors = palette_cols, name = "-log10(Adj. P)") +
    ggplot2::scale_x_continuous(expand = ggplot2::expansion(mult = c(0.03, 0.16))) +
    ggplot2::scale_size_continuous(range = c(2.4, 7.0), name = "Count") +
    ggplot2::labs(title = title_txt, subtitle = sub_txt, x = metric_label, y = NULL) +
    pub_theme
} else if (plot_kind == "heatmap") {
  cmp_df$star <- ifelse(
    cmp_df$adjustedPValue <= 0.001, "***",
    ifelse(cmp_df$adjustedPValue <= 0.01, "**",
      ifelse(cmp_df$adjustedPValue <= 0.05, "*", "")
    )
  )
  cmp_df$tileLabel <- ifelse(
    nzchar(cmp_df$star),
    paste0(cmp_df$overlapCount, " ", cmp_df$star),
    as.character(cmp_df$overlapCount)
  )
  rng <- range(cmp_df$metricVal, na.rm = TRUE)
  span <- max(rng[2] - rng[1], 1e-9)
  frac <- (cmp_df$metricVal - rng[1]) / span
  pal_idx <- pmin(length(palette_cols), pmax(1L, as.integer(round(frac * (length(palette_cols) - 1L))) + 1L))
  rgb_mat <- grDevices::col2rgb(palette_cols[pal_idx])
  lum <- (0.299 * rgb_mat[1, ] + 0.587 * rgb_mat[2, ] + 0.114 * rgb_mat[3, ]) / 255
  cmp_df$textCol <- ifelse(lum < 0.52, "#ffffff", "#0f172a")

  p <- ggplot2::ggplot(cmp_df, ggplot2::aes(x = cluster, y = termWrapped, fill = metricVal)) +
    ggplot2::geom_tile(color = "white", linewidth = 0.65) +
    ggplot2::geom_text(
      ggplot2::aes(label = tileLabel),
      size = base_size * 0.28,
      color = cmp_df$textCol,
      fontface = "bold"
    ) +
    ggplot2::scale_fill_gradientn(colors = palette_cols, name = metric_label) +
    ggplot2::labs(title = title_txt, subtitle = sub_txt, x = NULL, y = NULL) +
    pub_theme +
    ggplot2::theme(axis.text.x = ggplot2::element_text(angle = 25, hjust = 1))
} else if (plot_kind == "network") {
  # Bipartite Gene-Term Network: strictly disjoint inner ring (Terms) and
  # outward radial gene labels (Genes) so annotations never collide.
  net_terms <- utils::head(sub_df[order(sub_df$adjustedPValue, -sub_df$metricVal), , drop = FALSE], min(nrow(sub_df), 10L))
  max_genes <- max(8L, as.integer(nz(cfg$maxGenesNetwork, 32L)))
  edges_list <- list()
  for (r in seq_len(nrow(net_terms))) {
    tm_label <- trimws(as.character(net_terms$termDisplay[r]))
    if (is.na(tm_label) || !nzchar(tm_label)) next
    gs <- trimws(strsplit(net_terms$overlapGenes[r], ";", fixed = TRUE)[[1]])
    gs <- gs[!is.na(gs) & nzchar(gs)]
    if (!length(gs)) next
    edges_list[[r]] <- data.frame(
      term = tm_label,
      cluster = as.character(net_terms$clusterRaw[r]),
      gene = gs,
      stringsAsFactors = FALSE
    )
  }
  edges <- do.call(rbind, edges_list)
  if (is.null(edges) || nrow(edges) == 0L) stop("No gene overlaps for network")

  gene_freq <- sort(table(edges$gene), decreasing = TRUE)
  keep_genes <- names(utils::head(gene_freq, max_genes))
  edges <- edges[edges$gene %in% keep_genes, , drop = FALSE]
  uniq_terms <- unique(edges$term)
  uniq_genes <- names(sort(table(edges$gene), decreasing = TRUE))

  nt <- length(uniq_terms)
  ng <- length(uniq_genes)
  t_ang <- seq(0, 2 * pi, length.out = nt + 1L)[seq_len(nt)] - pi / 2
  g_ang <- seq(0, 2 * pi, length.out = ng + 1L)[seq_len(ng)] - pi / 2 + (pi / max(ng, 1L))

  term_nodes <- data.frame(
    node = uniq_terms,
    x = 0.42 * cos(t_ang),
    y = 0.42 * sin(t_ang),
    kind = "Term",
    degree = vapply(uniq_terms, function(tm) sum(edges$term == tm), integer(1)),
    cluster = vapply(uniq_terms, function(tm) {
      sub <- net_terms[net_terms$termDisplay == tm, , drop = FALSE]
      as.character(sub$clusterRaw[which.min(sub$adjustedPValue)][1])
    }, character(1)),
    stringsAsFactors = FALSE
  )
  deg_raw <- (g_ang * 180 / pi) %% 360
  flip <- deg_raw > 90 & deg_raw < 270
  gene_nodes <- data.frame(
    node = uniq_genes,
    x = 1.02 * cos(g_ang),
    y = 1.02 * sin(g_ang),
    lx = 1.09 * cos(g_ang),
    ly = 1.09 * sin(g_ang),
    ang = ifelse(flip, deg_raw - 180, deg_raw),
    hjust_val = ifelse(flip, 1, 0),
    kind = "Gene",
    degree = vapply(uniq_genes, function(g) sum(edges$gene == g), integer(1)),
    cluster = "Gene",
    stringsAsFactors = FALSE
  )

  pos_map <- stats::setNames(
    split(rbind(term_nodes[, c("x", "y")], gene_nodes[, c("x", "y")]), seq_len(nt + ng)),
    c(paste0("T::", term_nodes$node), paste0("G::", gene_nodes$node))
  )
  edges$x <- vapply(edges$term, function(tm) pos_map[[paste0("T::", tm)]]$x, numeric(1))
  edges$y <- vapply(edges$term, function(tm) pos_map[[paste0("T::", tm)]]$y, numeric(1))
  edges$xend <- vapply(edges$gene, function(g) pos_map[[paste0("G::", g)]]$x, numeric(1))
  edges$yend <- vapply(edges$gene, function(g) pos_map[[paste0("G::", g)]]$y, numeric(1))

  p <- ggplot2::ggplot() +
    ggplot2::geom_segment(
      data = edges,
      ggplot2::aes(x = x, y = y, xend = xend, yend = yend, color = cluster),
      alpha = 0.38,
      linewidth = 0.45
    ) +
    ggplot2::geom_point(
      data = gene_nodes,
      ggplot2::aes(x = x, y = y, size = degree),
      shape = 21,
      fill = "#E2E8F0",
      color = "#334155",
      stroke = 0.45
    ) +
    ggplot2::geom_point(
      data = term_nodes,
      ggplot2::aes(x = x, y = y, size = degree, fill = cluster),
      shape = 21,
      color = "black",
      stroke = 0.65
    ) +
    ggplot2::geom_text(
      data = gene_nodes,
      ggplot2::aes(x = lx, y = ly, label = node, angle = ang, hjust = hjust_val),
      size = base_size * 0.27,
      color = "#0f172a"
    ) +
    ggplot2::coord_equal(xlim = c(-1.42, 1.42), ylim = c(-1.42, 1.42), clip = "off") +
    ggplot2::scale_size_continuous(range = c(2.4, 7.0), name = "Degree") +
    ggplot2::labs(title = title_txt, subtitle = sub_txt) +
    ggplot2::theme_void(base_size = base_size, base_family = font_family) +
    ggplot2::theme(
      plot.title = ggplot2::element_text(face = "bold", size = base_size * 1.25, hjust = 0.02),
      plot.subtitle = ggplot2::element_text(size = base_size * 0.9, color = "#475569", hjust = 0.02),
      plot.margin = ggplot2::margin(14, 18, 14, 18)
    )

  if (requireNamespace("ggrepel", quietly = TRUE)) {
    p <- p +
      ggrepel::geom_label_repel(
        data = term_nodes,
        ggplot2::aes(x = x, y = y, label = wrap_label(node, 24L)),
        size = base_size * 0.27,
        fontface = "bold",
        fill = grDevices::adjustcolor("white", alpha.f = 0.90),
        box.padding = 0.35,
        point.padding = 0.35,
        xlim = c(-0.80, 0.80),
        ylim = c(-0.80, 0.80),
        max.overlaps = Inf,
        label.size = 0.22
      )
  } else {
    p <- p +
      ggplot2::geom_text(
        data = term_nodes,
        ggplot2::aes(x = x, y = y, label = wrap_label(node, 24L)),
        size = base_size * 0.27,
        fontface = "bold"
      )
  }
} else {
  stop(paste("Unsupported plotKind:", plot_kind))
}

out_dir <- nz(cfg$outputDir, getwd())
dir.create(out_dir, recursive = TRUE, showWarnings = FALSE)
stem <- nz(cfg$fileStem, "enrichr_plot")
formats <- vapply(nz(cfg$formats, list("pdf", "svg")), as.character, character(1))
width_in <- max(3.5, as.numeric(nz(cfg$widthIn, 8.5)))
height_in <- max(3.0, as.numeric(nz(cfg$heightIn, 6.2)))
dpi <- max(72L, as.integer(nz(cfg$dpi, 300L)))

written <- character(0)
for (fmt in unique(tolower(formats))) {
  target <- file.path(out_dir, paste0(stem, ".", fmt))
  if (fmt == "pdf") {
    dev_fn <- if (capabilities("cairo")) grDevices::cairo_pdf else grDevices::pdf
    ggplot2::ggsave(target, plot = p, device = dev_fn, width = width_in, height = height_in, units = "in")
    written <- c(written, target)
  } else if (fmt == "svg") {
    if (requireNamespace("svglite", quietly = TRUE)) {
      svglite::svglite(target, width = width_in, height = height_in)
      tryCatch(print(p), finally = grDevices::dev.off())
    } else {
      ggplot2::ggsave(target, plot = p, device = grDevices::svg, width = width_in, height = height_in, units = "in")
    }
    written <- c(written, target)
  } else if (fmt == "png") {
    if (requireNamespace("ragg", quietly = TRUE)) {
      ragg::agg_png(target, width = width_in, height = height_in, units = "in", res = dpi)
      tryCatch(print(p), finally = grDevices::dev.off())
    } else {
      ggplot2::ggsave(target, plot = p, width = width_in, height = height_in, units = "in", dpi = dpi)
    }
    written <- c(written, target)
  }
}

for (f in written) {
  cat(paste0("GENERATED_FILE:", normalizePath(f, winslash = "/", mustWork = FALSE), "\n"))
}
cat("[OK] Enrichment plot export finished\n")

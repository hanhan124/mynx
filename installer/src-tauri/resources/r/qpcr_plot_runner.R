# qPCR 专用绘图运行器：参数来自第 3 步工作台的 JSON。
args <- commandArgs(trailingOnly = TRUE)
if (!length(args)) stop("缺少 qPCR 绘图参数")

raw <- paste(readLines(args[[1]], warn = FALSE, encoding = "UTF-8"), collapse = "")
allow_install <- grepl('"installMissing"[[:space:]]*:[[:space:]]*true', raw)
ensure <- function(pkg) {
  if (!requireNamespace(pkg, quietly = TRUE)) {
    if (!allow_install) stop(sprintf("缺少 R 包 %s；请打开“允许按需安装”后重试。", pkg))
    message(sprintf("[安装] 正在安装 R 包：%s", pkg))
    install.packages(pkg, repos = "https://cloud.r-project.org", quiet = TRUE)
  }
}
ensure("jsonlite")
ensure("ggplot2")
ensure("scales")
cfg <- jsonlite::fromJSON(args[[1]], simplifyVector = FALSE)
`%||%` <- function(x, y) if (is.null(x) || length(x) == 0) y else x

# Convert the small inline markup used by the UI into a plotmath expression.
# Keeping this in the runner lets exported PNG/PDF/SVG files retain emphasis
# on only the gene name, e.g. "Normalize to <i>tbp</i>".
rich_label_expression <- function(label) {
  label <- as.character(label %||% "")
  if (!nzchar(trimws(label))) return(NULL)
  tag_re <- "<(bi|b|i)>|</(bi|b|i)>"
  matches <- gregexpr(tag_re, label, perl = TRUE)[[1]]
  parts <- list()
  styles <- character()
  cursor <- 1L
  add_part <- function(text, style) {
    if (!nzchar(text)) return()
    encoded <- encodeString(text, quote = "\"")
    if (identical(style, "bi")) encoded <- paste0("bolditalic(", encoded, ")")
    else if (identical(style, "b")) encoded <- paste0("bold(", encoded, ")")
    else if (identical(style, "i")) encoded <- paste0("italic(", encoded, ")")
    parts[[length(parts) + 1L]] <<- encoded
  }
  if (length(matches) == 1L && matches[[1]] == -1L) {
    add_part(label, "")
  } else {
    for (index in seq_along(matches)) {
      start <- matches[[index]]
      if (start > cursor) add_part(substr(label, cursor, start - 1L), if (length(styles)) styles[[length(styles)]] else "")
      tag <- regmatches(label, gregexpr(tag_re, label, perl = TRUE))[[1]][[index]]
      if (startsWith(tag, "</")) {
        if (length(styles)) styles <- styles[-length(styles)]
      } else {
        styles <- c(styles, sub("[<>]", "", tag))
      }
      cursor <- start + attr(matches, "match.length")[[index]]
    }
    if (cursor <= nchar(label)) add_part(substr(label, cursor), if (length(styles)) styles[[length(styles)]] else "")
  }
  if (!length(parts)) return(NULL)
  parse(text = paste0("paste(", paste(unlist(parts), collapse = ", "), ", sep=\"\")"))[[1]]
}

# Italicize only the selected reference gene in a plain-text Y-axis title.
# Build plotmath from quoted string literals so arbitrary gene labels are not
# interpreted as R syntax or as inline markup.
reference_y_label_expression <- function(label, reference, italic = TRUE) {
  label <- as.character(label %||% "")
  reference <- as.character(reference %||% "")
  if (!nzchar(trimws(label))) return(NULL)
  if (!isTRUE(italic) || !nzchar(reference)) return(rich_label_expression(label))
  starts <- gregexpr(reference, label, fixed = TRUE)[[1]]
  if (length(starts) == 1L && starts[[1]] < 0L) return(rich_label_expression(label))
  lengths <- attr(starts, "match.length")
  parts <- character()
  cursor <- 1L
  quoted_reference <- encodeString(reference, quote = "\"")
  for (index in seq_along(starts)) {
    if (starts[[index]] > cursor) {
      parts <- c(parts, encodeString(substr(label, cursor, starts[[index]] - 1L), quote = "\""))
    }
    parts <- c(parts, paste0("italic(", quoted_reference, ")"))
    cursor <- starts[[index]] + lengths[[index]]
  }
  if (cursor <= nchar(label)) parts <- c(parts, encodeString(substr(label, cursor), quote = "\""))
  parse(text = paste0("paste(", paste(parts, collapse = ", "), ", sep=\"\")"))[[1]]
}

heatmap_palette_colors <- function(name) {
  switch(as.character(name %||% "blue-white-red"),
    viridis = c("#440154", "#3B528B", "#21918C", "#5DC863", "#FDE725"),
    plasma = c("#0D0887", "#7E03A8", "#CC4778", "#F89540", "#F0F921"),
    inferno = c("#000004", "#420A68", "#932667", "#DD513A", "#FBAE23", "#FCFFA4"),
    cividis = c("#00204C", "#414C6D", "#787D85", "#B7A97A", "#FDE737"),
    rdbu = c("#2166AC", "#67A9CF", "#F7F7F7", "#EF8A62", "#B2182B"),
    spectral = c("#5E4FA2", "#3288BD", "#66C2A5", "#ABDDA4", "#E6F598", "#FFFFBF", "#FEE08B", "#FDAE61", "#F46D43", "#D53E4F", "#9E0142"),
    `green-white-purple` = c("#1B7837", "#A6DBA0", "#F7F7F7", "#D8BFD8", "#762A83"),
    c("#2166AC", "#F7F7F7", "#B2182B")
  )
}

as_bool <- function(x, fallback = FALSE) isTRUE(as.logical(x %||% fallback)[1])
as_num <- function(x, fallback) {
  v <- suppressWarnings(as.numeric(x %||% fallback)[1])
  if (!is.finite(v)) fallback else v
}
safe_name <- function(x) {
  x <- gsub("[\\/:*?\"<>|]", "_", as.character(x))
  x <- gsub("\\s+", "_", x)
  substr(x, 1, 80)
}
clean_group <- function(x) trimws(gsub("[\\r\\n]", "", as.character(x)))
wrap_plus <- function(x) gsub("\\+", "+\\n", as.character(x))
nice_y <- function(target, n_breaks = 5) {
  bk <- pretty(c(0, target), n = n_breaks)
  list(upper = max(bk), breaks = bk)
}
smart_size <- function(n_groups, n_ann = 0) {
  if (n_groups <= 3) { w <- 3.8; h <- 4.5
  } else if (n_groups <= 5) { w <- n_groups * 1.3; h <- 4.8
  } else if (n_groups <= 8) { w <- 4.5 + (n_groups - 5) * 0.7; h <- 5.0
  } else { w <- min(12, 6.6 + (n_groups - 8) * 0.55); h <- min(7, 5.0 + (n_groups - 8) * 0.15) }
  h <- h + min(1.5, n_ann * 0.18)
  if (!as_bool(cfg$autoSize, FALSE)) { w <- as_num(cfg$width, 5); h <- as_num(cfg$height, 4) }
  list(w = w, h = max(3.5, h))
}

save_figure <- function(path, plot, format, width, height, dpi) {
  if (format == "svg") ensure("svglite")
  device <- if (format == "pdf" && capabilities("cairo")) grDevices::cairo_pdf else format
  args <- list(filename = path, plot = plot, width = width, height = height, dpi = dpi, device = device, bg = "white")
  if (format == "tiff") args$compression <- "lzw"
  do.call(ggplot2::ggsave, args)
  message(sprintf("[save] %s", basename(path)))
}

expression_rows <- function() {
  lapply(cfg$expression$rows, function(row) {
    row$repeats <- as.numeric(unlist(row$repeats))
    row$supplied_average <- row$average %||% NA_real_
    row$supplied_stdev <- row$stdev %||% NA_real_
    # Individual observations are the source of truth whenever they exist.
    # Keep imported summaries for QC, but don't draw bars that disagree with
    # the visible observations or the values used for statistical tests.
    if (length(row$repeats)) {
      row$average <- mean(row$repeats)
      if (length(row$repeats) >= 2) row$stdev <- stats::sd(row$repeats)
    }
    row
  })
}

plot_pairs <- function(groups, gene) {
  mode <- cfg$sigMode
  empty <- matrix(character(), nrow = 2)
  if (length(groups) < 2) return(empty)
  if (mode == "custom") {
    pairs <- Filter(function(p) {
      scope <- as.character(p$gene %||% "ALL")
      if (!nzchar(scope)) scope <- "ALL"
      (scope == "ALL" || identical(scope, gene)) && p$control %in% groups &&
        p$treatment %in% groups && p$control != p$treatment
    }, cfg$customPairs)
    if (!length(pairs)) return(empty)
    pairs <- vapply(pairs, function(p) c(p$control, p$treatment), character(2))
    keys <- apply(pairs, 2, function(pair) paste(sort(match(pair, groups)), collapse = "/"))
    return(pairs[, !duplicated(keys), drop = FALSE])
  }
  if (mode == "all") return(combn(groups, 2))
  if (mode == "adjacent") return(rbind(head(groups, -1), tail(groups, -1)))
  control <- switch(mode, vs_last = tail(groups, 1), vs_control = cfg$controlGroup, groups[[1]])
  if (!control %in% groups) return(empty)
  others <- groups[groups != control]
  rbind(rep(control, length(others)), others)
}

p_stars <- function(p) {
  if (is.na(p)) NA_character_ else if (p < 1e-4) "****" else if (p < 1e-3) "***" else if (p < 1e-2) "**" else if (p < 0.05) "*" else "ns"
}

with_local_seed <- function(seed, fn) {
  had_seed <- exists(".Random.seed", envir = .GlobalEnv, inherits = FALSE)
  if (had_seed) previous_seed <- get(".Random.seed", envir = .GlobalEnv, inherits = FALSE)
  on.exit({
    if (had_seed) assign(".Random.seed", previous_seed, envir = .GlobalEnv)
    else if (exists(".Random.seed", envir = .GlobalEnv, inherits = FALSE)) {
      rm(".Random.seed", envir = .GlobalEnv)
    }
  }, add = TRUE)
  set.seed(seed)
  fn()
}

stable_seed <- function(key) {
  chars <- utf8ToInt(enc2utf8(key))
  as.integer((sum(as.double(chars) * seq_along(chars)) %% 2147483646) + 1)
}

bootstrap_ci <- function(samples, statistic, key, replicates = 2000L) {
  if (length(samples) < 2L || any(lengths(samples) < 2L)) return(c(NA_real_, NA_real_))
  values <- with_local_seed(stable_seed(key), function() {
    replicate(replicates, {
      resampled <- lapply(samples, function(x) sample(x, length(x), replace = TRUE))
      tryCatch(statistic(resampled), error = function(e) NA_real_)
    })
  })
  values <- values[is.finite(values)]
  if (length(values) < ceiling(replicates * 0.9)) return(c(NA_real_, NA_real_))
  unname(stats::quantile(values, c(0.025, 0.975), names = FALSE, type = 6))
}

rank_biserial <- function(x, y) {
  nx <- length(x); ny <- length(y)
  if (!nx || !ny) return(NA_real_)
  y_sorted <- sort(y)
  below <- findInterval(x, y_sorted, left.open = TRUE)
  at_or_below <- findInterval(x, y_sorted)
  probability_superiority <- mean((below + 0.5 * (at_or_below - below)) / ny)
  2 * probability_superiority - 1
}

location_shift_estimate <- function(x, y, approximation = NA_real_) {
  pair_count <- as.double(length(x)) * length(y)
  if (pair_count <= 1e6) return(stats::median(as.vector(outer(x, y, `-`))))
  approximation
}

kruskal_eta_squared_h <- function(samples, h = NULL) {
  group_count <- length(samples)
  values <- unlist(samples, use.names = FALSE)
  sample_count <- length(values)
  if (group_count < 2L || sample_count <= group_count) return(NA_real_)
  if (is.null(h)) {
    test <- tryCatch(stats::kruskal.test(samples), error = function(e) NULL)
    if (is.null(test) || !is.finite(test$statistic)) return(NA_real_)
    h <- unname(test$statistic)
  }
  (h - group_count + 1) / (sample_count - group_count)
}

group_tests <- function(rows, groups, gene, include_intervals = TRUE) {
  pairs <- plot_pairs(groups, gene)
  if (!isTRUE(cfg$enableStats) || !ncol(pairs) || !any(lengths(lapply(rows, `[[`, "repeats")))) return(NULL)
  source_repeats <- setNames(lapply(rows, `[[`, "repeats"), groups)
  n <- lengths(source_repeats)
  scale <- as.character(cfg$barOptions$statScale %||% "log2")
  needs_log2 <- identical(scale, "log2")
  scale_invalid <- needs_log2 && any(unlist(source_repeats, use.names = FALSE) <= 0)
  repeats <- if (needs_log2 && !scale_invalid) lapply(source_repeats, log2) else source_repeats
  requested <- as.character(cfg$statTest %||% "auto")
  planned <- cfg$sigMode %in% c("vs_first", "vs_last", "vs_control", "custom")
  exploratory <- cfg$sigMode %in% c("all", "adjacent")
  method <- if (requested == "auto") {
    if (exploratory && sum(n >= 2) >= 3 && all(n >= 2)) "anova" else "t.test"
  } else if (planned && requested %in% c("anova", "kruskal.test")) {
    message(sprintf("[WARN] planned comparison (%s) uses pairwise Welch t-tests; %s was requested, matching the 5.1 rule.",
      cfg$sigMode, requested))
    "t.test"
  } else requested
  # Integer factor levels keep group names containing '-' unambiguous in Tukey contrasts.
  raw <- data.frame(id = factor(rep(seq_along(groups), n), levels = seq_along(groups)),
    value = unlist(repeats, use.names = FALSE))
  usable <- droplevels(raw[as.integer(raw$id) %in% which(n >= 2), , drop = FALSE])
  usable_groups <- nlevels(usable$id)
  all_groups_usable <- all(n >= 2)
  omnibus <- NA_real_
  omnibus_effect <- NA_real_
  omnibus_effect_ci <- c(NA_real_, NA_real_)
  tukey <- NULL
  if (!scale_invalid && all_groups_usable && usable_groups >= 2 && method == "anova") {
    fit <- tryCatch(stats::aov(value ~ id, data = usable), error = function(e) NULL)
    if (!is.null(fit)) {
      omnibus <- tryCatch(summary(fit)[[1]][["Pr(>F)"]][1], error = function(e) NA_real_)
      tukey <- tryCatch(stats::TukeyHSD(fit)$id, error = function(e) NULL)
    }
  }
  if (!scale_invalid && all_groups_usable && usable_groups >= 3 && method == "welch.anova") {
    omnibus <- tryCatch(stats::oneway.test(value ~ id, data = usable, var.equal = FALSE)$p.value,
      error = function(e) NA_real_)
  }
  if (!scale_invalid && all_groups_usable && usable_groups >= 2 && method == "kruskal.test") {
    kw <- tryCatch(stats::kruskal.test(value ~ id, data = usable), error = function(e) NULL)
    if (!is.null(kw)) {
      omnibus <- kw$p.value
      omnibus_effect <- kruskal_eta_squared_h(repeats, unname(kw$statistic))
      if (include_intervals) omnibus_effect_ci <- bootstrap_ci(repeats, kruskal_eta_squared_h,
        paste(gene, "kruskal-omnibus", sep = "|"))
    }
  }
  method_label <- switch(method,
    anova = "Tukey HSD", kruskal.test = "Wilcoxon 秩和检验",
    wilcox.test = "Wilcoxon 秩和检验", "Welch t 检验")
  omnibus_label <- switch(method,
    anova = "One-way ANOVA", welch.anova = "Welch ANOVA",
    kruskal.test = "Kruskal-Wallis", "")
  omnibus_status <- if (scale_invalid) "未执行：log2 尺度要求所有 Repeat > 0"
    else if (requested == "auto" && exploratory && length(groups) >= 3 && !all_groups_usable) "未执行：总体检验要求每组至少 2 个有效 Repeat"
    else if (method %in% c("anova", "welch.anova", "kruskal.test") && !all_groups_usable) "未执行：总体检验要求每组至少 2 个有效 Repeat"
    else if (nzchar(omnibus_label) && is.finite(omnibus)) "已检验"
    else if (nzchar(omnibus_label)) "未计算：数据变异不足或检验失败"
    else "所选检验不含总体检验"
  adjustment <- if (method == "anova") "Tukey HSD（基因内）" else as.character(cfg$pAdjustMethod %||% "holm")
  result <- lapply(seq_len(ncol(pairs)), function(i) {
    g1 <- pairs[1, i]; g2 <- pairs[2, i]
    a_source <- source_repeats[[g1]]; b_source <- source_repeats[[g2]]
    a <- repeats[[g1]]; b <- repeats[[g2]]
    n1 <- length(a_source); n2 <- length(b_source)
    p <- adjusted <- statistic <- df <- ci_low <- ci_high <- d <- g <- NA_real_
    location_shift <- effect_size <- effect_ci_low <- effect_ci_high <- NA_real_
    ci_type <- location_shift_type <- effect_size_type <- ""
    status <- "样本量不足"
    if (scale_invalid) {
      status <- "log2 检验要求该基因所有 Repeat > 0"
    } else if (method == "anova" && !all_groups_usable) {
      status <- "未执行：经典 ANOVA + Tukey 要求每组至少 2 个有效 Repeat"
    } else if (min(n1, n2) >= 2) {
      if (!method %in% c("wilcox.test", "kruskal.test")) {
        pooled <- sqrt(((n1 - 1) * var(a) + (n2 - 1) * var(b)) / (n1 + n2 - 2))
        if (is.finite(pooled) && pooled > 0) {
          d <- (mean(b) - mean(a)) / pooled
          nu <- n1 + n2 - 2
          g <- d * exp(lgamma(nu / 2) - log(nu / 2) / 2 - lgamma((nu - 1) / 2))
        }
      }
      if (method == "anova") {
        ids <- match(c(g1, g2), groups)
        key <- paste(max(ids), min(ids), sep = "-")
        if (!is.null(tukey) && key %in% rownames(tukey)) {
          adjusted <- tukey[key, "p adj"]
          interval <- tukey[key, c("lwr", "upr")]
          if (ids[1] > ids[2]) interval <- -rev(interval)
          ci_low <- interval[1]; ci_high <- interval[2]
          ci_type <- "Tukey 同时均值差区间"
        }
      } else {
        test <- tryCatch(
          if (method %in% c("wilcox.test", "kruskal.test")) stats::wilcox.test(b, a,
            exact = FALSE, conf.int = include_intervals, conf.level = 0.95)
          else stats::t.test(b, a, var.equal = FALSE),
          error = function(e) NULL
        )
        if (!is.null(test)) {
          p <- test$p.value; statistic <- unname(test$statistic)
          if (length(test$parameter)) df <- unname(test$parameter)
          if (length(test$conf.int)) { ci_low <- test$conf.int[1]; ci_high <- test$conf.int[2] }
          if (method %in% c("wilcox.test", "kruskal.test")) {
            ci_type <- "Wilcoxon 位置位移区间（正态近似，连续性校正）"
            if (include_intervals) {
              approximation <- if (length(test$estimate)) unname(test$estimate[1]) else NA_real_
              location_shift <- location_shift_estimate(b, a, approximation)
              location_shift_type <- if (as.double(n1) * n2 <= 1e6) {
                "Hodges-Lehmann：所有 Group_2 − Group_1 配对差值的中位数"
              } else "Wilcoxon 位置位移近似估计（配对差数量超过直接计算上限）"
              effect_size <- rank_biserial(b, a)
              effect_size_type <- "秩二列相关（Cliff's delta；Group_2 相对 Group_1）"
              effect_ci <- bootstrap_ci(list(b, a), function(samples) {
                rank_biserial(samples[[1]], samples[[2]])
              }, paste(gene, g1, g2, "rank-biserial", sep = "|"))
              effect_ci_low <- effect_ci[1]; effect_ci_high <- effect_ci[2]
            }
          } else {
            ci_type <- "Welch 均值差区间"
          }
        }
      }
      status <- if (is.finite(p) || is.finite(adjusted)) "已检验" else "数据变异不足或无法计算"
    }
    data.frame(Gene = gene, Group_1 = g1, Group_2 = g2, n1, n2,
      MeanDiff = if (min(n1, n2) > 0) mean(b_source) - mean(a_source) else NA_real_,
      FoldChange = if (min(n1, n2) > 0 && mean(a_source) > 0) mean(b_source) / mean(a_source) else NA_real_,
      TestScale = if (needs_log2) "log2(expression)" else "expression",
      TestMeanDiff = if (!scale_invalid && min(n1, n2) > 0) mean(b) - mean(a) else NA_real_,
      Location_shift = location_shift, Location_shift_type = location_shift_type,
      CI95_low = ci_low, CI95_high = ci_high, CI95_type = ci_type,
      Effect_size = effect_size, Effect_size_type = effect_size_type,
      Effect_CI95_low = effect_ci_low, Effect_CI95_high = effect_ci_high,
      Statistic = statistic, df,
      P_raw = p, P_adj_within_gene = adjusted, P_adj = adjusted, Cohen_d = d, Hedges_g = g,
      Test = method_label, Adjustment = adjustment, Omnibus_P = omnibus,
      Omnibus_effect_size = omnibus_effect,
      Omnibus_effect_size_type = if (method == "kruskal.test") "Kruskal-Wallis eta-squared based on H (eta2_H): (H - k + 1)/(N - k)" else "",
      Omnibus_effect_CI95_low = omnibus_effect_ci[1], Omnibus_effect_CI95_high = omnibus_effect_ci[2],
      Omnibus_test = omnibus_label, Omnibus_status = omnibus_status,
      Status = status, stringsAsFactors = FALSE)
  })
  result <- do.call(rbind, result)
  if (method != "anova") {
    result$P_adj_within_gene <- stats::p.adjust(result$P_raw,
      method = as.character(cfg$pAdjustMethod %||% "holm"), n = nrow(result))
    result$P_adj <- result$P_adj_within_gene
  }
  result$Significance <- vapply(result$P_adj, p_stars, character(1))
  result
}

adjust_test_family <- function(test_by_gene) {
  indexes <- which(!vapply(test_by_gene, is.null, logical(1)))
  if (!length(indexes)) return(test_by_gene)
  scope <- as.character(cfg$barOptions$adjustmentScope %||% "all-tests")
  method <- as.character(cfg$pAdjustMethod %||% "holm")
  if (identical(scope, "all-tests")) {
    omnibus_raw <- vapply(indexes, function(i) test_by_gene[[i]]$Omnibus_P[[1]], numeric(1))
    omnibus_adjusted <- stats::p.adjust(omnibus_raw, method = method, n = length(omnibus_raw))
    input <- unlist(lapply(indexes, function(i) {
      tests <- test_by_gene[[i]]
      if (all(tests$Test == "Tukey HSD")) tests$P_adj_within_gene else tests$P_raw
    }), use.names = FALSE)
    adjusted <- stats::p.adjust(input, method = method, n = length(input))
    offset <- 0L
    for (i in indexes) {
      tests <- test_by_gene[[i]]
      count <- nrow(tests)
      tests$P_adj <- adjusted[seq.int(offset + 1L, offset + count)]
      tests$Omnibus_P_adj <- omnibus_adjusted[match(i, indexes)]
      tests$Omnibus_adjustment <- paste0(method, " across gene-level omnibus tests")
      tests$Adjustment <- if (all(tests$Test == "Tukey HSD")) {
        paste0("Tukey HSD within gene + ", method, " across all tests")
      } else paste0(method, " across all gene-comparison tests")
      tests$Significance <- vapply(tests$P_adj, p_stars, character(1))
      test_by_gene[[i]] <- tests
      offset <- offset + count
    }
  } else {
    for (i in indexes) {
      tests <- test_by_gene[[i]]
      tests$P_adj <- tests$P_adj_within_gene
      tests$Omnibus_P_adj <- tests$Omnibus_P
      tests$Omnibus_adjustment <- "未跨基因校正"
      tests$Adjustment <- if (all(tests$Test == "Tukey HSD")) "Tukey HSD within gene" else paste0(method, " within gene")
      tests$Significance <- vapply(tests$P_adj, p_stars, character(1))
      test_by_gene[[i]] <- tests
    }
  }
  test_by_gene
}

describe_rows <- function(rows) {
  do.call(rbind, lapply(rows, function(row) {
    r <- row$repeats; n <- length(r)
    avg <- if (n) mean(r) else NA_real_
    sd <- if (n >= 2) stats::sd(r) else NA_real_
    se <- sd / sqrt(n)
    half_ci <- if (n >= 2) stats::qt(0.975, n - 1) * se else NA_real_
    supplied_avg <- row$supplied_average %||% row$average
    supplied_sd <- row$supplied_stdev %||% row$stdev %||% NA_real_
    plot_mean <- row$average
    plot_sd <- row$stdev %||% NA_real_
    differs <- function(a, b) is.finite(a) && is.finite(b) && abs(a - b) > 1e-6 * max(abs(b), .Machine$double.eps)
    qc <- if (!n) "仅汇总值；样本量未提供"
      else if (!is.finite(supplied_avg) && !is.finite(supplied_sd)) "未提供汇总值；已从 Repeat 计算"
      else if (!is.finite(supplied_avg) || !is.finite(supplied_sd)) "汇总值不完整；已从 Repeat 补齐"
      else if (differs(plot_mean, supplied_avg) || differs(plot_sd, supplied_sd)) "不一致"
      else "一致"
    data.frame(Gene = row$gene, Group = row$group, Repeat_count = n,
      Supplied_Average = supplied_avg, Supplied_SD = supplied_sd,
      Plot_mean = plot_mean, Plot_SD = plot_sd,
      Repeat_mean = avg, Repeat_SD = sd, SEM = se, Median = if (n) median(r) else NA_real_,
      CI95_low = avg - half_ci, CI95_high = avg + half_ci, QC = qc)
  }))
}

write_report <- function(rows, comparisons, error_type) {
  ensure("openxlsx")
  desc <- describe_rows(rows)
  comparisons <- do.call(rbind, comparisons)
  tested <- if (is.null(comparisons)) NULL else comparisons[is.finite(comparisons$P_adj), , drop = FALSE]
  n <- range(desc$Repeat_count)
  n_label <- if (n[1] == n[2]) as.character(n[1]) else paste(n, collapse = "–")
  scope <- as.character(cfg$barOptions$adjustmentScope %||% "all-tests")
  adjust_method <- as.character(cfg$pAdjustMethod %||% "holm")
  has_tukey <- !is.null(comparisons) && "Test" %in% names(comparisons) && any(comparisons$Test == "Tukey HSD")
  correction_note <- if (identical(scope, "all-tests")) {
    pairwise_note <- if (has_tukey) paste0("经典 ANOVA 的比较先在基因内使用 Tukey HSD，再对所有基因 × 比较对使用 ", adjust_method, " 校正。")
      else paste0("对所有基因的可检验 Gene × 比较对统一使用 ", adjust_method, " 校正。")
    paste0(pairwise_note, "各基因总体检验单独组成一个检验族，并跨基因使用 ", adjust_method, " 校正；见 Omnibus_P_adj。")
  } else "多重校正分别在每个基因的比较对内进行；不同基因之间未校正。总体检验 P 值也未跨基因校正。"
  scale <- as.character(cfg$barOptions$statScale %||% "log2")
  scale_note <- if (identical(scale, "log2")) {
    "组间推断在 log2(单个表达量) 尺度进行；图中均值和误差棒保留表达量原尺度。log2 需要所有 Repeat 值大于零。若表达量按 2^-ΔCt/2^-ΔΔCt 计算，log2 转换在代数上等于 −ΔCt/−ΔΔCt；将 ΔΔCt 法结果解释为真实相对倍数变化，要求目标和内参扩增效率接近 100% 且相近。导入表不含扩增效率元数据，本模块也不验证内参稳定性。"
  } else "组间推断在输入表达量原尺度进行。"
  normalization <- if (is.null(cfg$referenceGene)) "分析使用导入表中的表达量。" else {
    method <- if (identical(cfg$normalization, "control-relative")) "2^−ΔΔCt" else "2^−ΔCt"
    sprintf("采用 %s 法计算相对表达量，内参为 %s。", method, cfg$referenceGene)
  }
  bars <- switch(error_type, sd = "柱高为均值，误差棒显示均值 ± 1 个标准差；表达量下限为 0，向下部分在 0 处截断。", sem = "柱高为均值，误差棒显示均值 ± 1 个标准误（SD/√n），仅用于 n ≥ 2 的组；向下部分在 0 处截断。", "柱高为均值。")
  tests <- if (!isTRUE(cfg$enableStats)) "未执行组间统计：尚未确认 Repeat 对应相互独立且未配对的生物学样本。" else if (is.null(tested) || !nrow(tested)) "本次未获得可用的组间检验结果。" else sprintf(
    "基于重复值进行组间比较。实际使用的方法为 %s。比较对按以下策略校正：%s。以调整后的 P < 0.05 判定显著性。",
    paste(unique(sub("^ +| +$", "", paste(tested$Omnibus_test, tested$Test))), collapse = "、"),
    paste(unique(tested$Adjustment), collapse = "、"))
  notes <- c(paste0(normalization, bars, "每个 Gene × Group 有效 Repeat 观测数为 ", n_label, "。", tests),
    scale_note, correction_note,
    "Welch t 检验及 Wilcoxon 秩和检验为双侧。Kruskal-Wallis 对应的逐对比较使用 Wilcoxon 秩和检验。",
    "默认检验按各组独立处理；当前不支持同一供者/样本跨组配对、重复测量或区组设计。Omnibus_P 是总体检验原始 P 值，Omnibus_P_adj 是其校正值。",
    "自动模式下，所有组两两或仅相邻组比较且至少三组、每组均有至少两个有效 Repeat 时使用经典单因素 ANOVA + Tukey HSD；两组比较、计划比较及不完整组别的可执行比较使用 Welch t 检验。不完整组别会明确标记总体检验未执行。计划比较中若手动选择 ANOVA 或 Kruskal-Wallis，按 5.1 规则改用逐对 Welch t 检验并在运行日志提示。经典 ANOVA + Tukey HSD 需要近似正态残差及方差齐性；软件不自动检验这些假设。",
    "组间推断仅在用户确认 Repeat 对应相互独立且未配对的生物学样本后执行；软件无法从汇总表辨别生物学重复与技术复孔。",
    "软件不自动判定离群值；小样本应结合原始点和实验设计解释。",
    "Welch t 检验和 ANOVA/Tukey 比较报告 Cohen_d 与小样本校正 Hedges_g；Wilcoxon 秩和比较不报告 d/g，而报告秩二列相关（等价于 Cliff's delta，范围 −1 至 1；正值表示 Group_2 值倾向高于 Group_1），其 95% CI 由每组内分层百分位 Bootstrap（2,000 次）估计。Kruskal-Wallis 总体效应量报告 H-based eta-squared（eta2_H）= (H − k + 1)/(N − k)，并以相同 Bootstrap 方法给出 95% CI。小样本时 Bootstrap 区间可能不稳定。",
    "P_raw 为逐对原始 P 值；Tukey HSD 直接生成基因内校正 P 值，因此 P_raw 留空。CI95_low/high 对 Welch 和 Tukey 表示 TestScale 上的均值差；对 Wilcoxon 表示 Group_2 − Group_1 的位置位移区间，不应称作中位数差。配对差值数不超过 1,000,000 时，Location_shift 是 Hodges-Lehmann 估计（所有跨组配对差值的中位数）；区间由 Wilcoxon 正态近似并作连续性校正。秩二列相关的区间单独列于 Effect_CI95_low/high。除 Tukey 同时区间外，其他逐对区间是未作多重比较校正的点态 95% CI；P 值仍按 Adjustment 列说明校正。MeanDiff 是原尺度算术均值差，FoldChange 是两组原尺度算术均值之比。",
    "存在 Repeat 值时，图中柱高和 SD/SEM 从 Repeat 重新计算；Descriptives 页保留输入 Average/Stdev，并标记其与 Repeat 重算值的差异。仅提供汇总值时，实际样本量未知，不能执行组间检验。",
    "最多绘制 30 组显著性括号；超过时仅省略图上括号，完整比较仍保留在报告中。",
    "请按实验记录补充重复的类型与独立性、校准组及其余实验条件。",
    paste("统计分析与绘图软件", R.version.string, "ggplot2", utils::packageVersion("ggplot2")))
  if (!is.null(cfg$filePath) && nzchar(cfg$filePath)) notes <- c(notes, paste("数据来源", basename(cfg$filePath)))
  wb <- openxlsx::createWorkbook()
  tables <- list(Comparisons = comparisons %||% data.frame(Status = "无可执行比较"),
    Descriptives = desc, Methods = data.frame(Methods = notes))
  for (name in names(tables)) {
    tab <- tables[[name]]
    openxlsx::addWorksheet(wb, name)
    openxlsx::writeData(wb, name, tab, withFilter = name != "Methods")
    openxlsx::freezePane(wb, name, firstRow = TRUE)
    openxlsx::setColWidths(wb, name, cols = seq_along(tab), widths = if (name == "Methods") 105 else 17)
    if (name == "Methods") {
      openxlsx::addStyle(wb, name, openxlsx::createStyle(wrapText = TRUE, valign = "top"),
        rows = seq_len(nrow(tab)) + 1L, cols = 1)
      heights <- pmin(180, pmax(62, ceiling(nchar(as.character(tab$Methods)) / 110) * 15))
      openxlsx::setRowHeights(wb, name, rows = seq_len(nrow(tab)) + 1L, heights = heights)
    }
  }
  # openxlsx registers drawing parts even on sheets containing only cells.
  # Remove those empty references so strict OOXML readers can open the report.
  wb$worksheets_rels <- lapply(wb$worksheets_rels, function(rels) {
    rels[!grepl('Target="../drawings/', rels, fixed = TRUE)]
  })
  for (i in seq_along(wb$worksheets)) wb$worksheets[[i]]$drawing <- character()
  wb$Content_Types <- wb$Content_Types[!grepl('PartName="/xl/drawings/', wb$Content_Types, fixed = TRUE)]
  path <- file.path(cfg$outputDir, "statistical_report.xlsx")
  openxlsx::saveWorkbook(wb, path, overwrite = TRUE)
  message(sprintf("[save] %s", basename(path)))
}

draw_bar <- function(rows, gene, groups, tests) {
  o <- cfg$barOptions
  num <- function(values, field, fallback = NA_real_) vapply(values, function(row) row[[field]] %||% fallback, numeric(1))
  pd <- data.frame(x = seq_along(groups), y = num(rows, "average"))
  reps <- lapply(rows, `[[`, "repeats")
  n <- lengths(reps)
  errors <- switch(o$errorType, none = rep(NA_real_, length(rows)), sem = ifelse(n >= 2, num(rows, "stdev") / sqrt(n), NA_real_), num(rows, "stdev"))
  pd$bottom <- pmax(0, pd$y - errors)
  pd$top <- pd$y + errors
  points <- data.frame(x = rep(pd$x, n), y = as.numeric(unlist(reps)))
  peak <- max(c(pd$y, pd$top, if (isTRUE(cfg$showRawPoints)) points$y), na.rm = TRUE)
  scientific <- o$yScientific == "on" || (o$yScientific == "auto" && (peak >= 100 || round(peak, 1) == 0))
  exponent <- if (scientific && peak > 0) floor(log10(peak)) else 0
  unit <- if (scientific && peak > 0) 10^max(-307, exponent) else 1
  exponent <- max(-307, exponent)
  pd$y <- pd$y / unit; pd$bottom <- pd$bottom / unit; pd$top <- pd$top / unit; points$y <- points$y / unit
  peak <- peak / unit
  usable_peak <- if (peak > 0) peak else 1
  width <- cfg$width; height <- cfg$height
  if (isTRUE(cfg$autoSize)) {
    size <- smart_size(length(groups))
    width <- size$w; height <- size$h
  }
  if (!is.finite(width) || !is.finite(height) || min(width, height) <= 0 || max(width, height) > 20) stop("图幅须大于 0 且不超过 508 mm。")
  bar_width <- if (cfg$barWidth > 0) cfg$barWidth else if (length(groups) <= 4) 0.6 else if (length(groups) <= 8) 0.5 else max(0.35, 4.5 / length(groups))
  p <- ggplot2::ggplot(pd, ggplot2::aes(x, y)) +
    ggplot2::geom_col(width = bar_width, fill = cfg$barFill, colour = if (o$barOutline) cfg$barBorder else NA, linewidth = cfg$barBorderWidth)
  error_rows <- pd[is.finite(pd$top), , drop = FALSE]
  if (nrow(error_rows)) {
    p <- p + ggplot2::geom_linerange(data = error_rows, ggplot2::aes(ymin = bottom, ymax = top), linewidth = cfg$errorWidth, colour = cfg$errorColor)
    if (cfg$errorCap > 0) {
      p <- p + ggplot2::geom_errorbar(data = error_rows, ggplot2::aes(ymin = bottom, ymax = bottom),
        width = cfg$errorCap, linewidth = o$errorCapWidth, colour = cfg$errorColor)
      p <- p + ggplot2::geom_errorbar(data = error_rows, ggplot2::aes(ymin = top, ymax = top),
        width = cfg$errorCap, linewidth = o$errorCapWidth, colour = cfg$errorColor)
    }
  }
  if (isTRUE(cfg$showRawPoints) && nrow(points)) {
    p <- p + ggplot2::geom_point(data = points, size = o$pointSize, colour = o$pointColor,
      alpha = 0.8, position = ggplot2::position_jitter(width = o$pointJitter, height = 0, seed = 42))
  }

  ann <- if (isTRUE(cfg$showStats) && !is.null(tests)) tests[is.finite(tests$P_adj) & (cfg$showNs | tests$Significance != "ns"), , drop = FALSE] else NULL
  if (!is.null(ann) && nrow(ann) > 30L) {
    message(sprintf("[WARN] %d 个比较对超过图上括号上限 30；省略图面括号，完整结果仍写入统计报告。", nrow(ann)))
    ann <- NULL
  }
  upper <- usable_peak * 1.05
  if (!is.null(ann) && nrow(ann)) {
    g1 <- match(ann$Group_1, groups); g2 <- match(ann$Group_2, groups)
    ann$xa <- pmin(g1, g2); ann$xb <- pmax(g1, g2)
    ann <- ann[order(ann$xb - ann$xa, ann$xa), , drop = FALSE]
    p_text <- vapply(ann$P_adj, function(p_value) {
      if (!is.finite(p_value)) return("P = NA")
      if (p_value < 1e-4) return("P < 0.0001")
      if (p_value < 1e-3) return("P < 0.001")
      paste0("P = ", formatC(p_value, format = "f", digits = 3))
    }, character(1))
    ann$label <- switch(cfg$labelStyle, p = p_text, both = paste(ann$Significance, p_text, sep = "\n"), ann$Significance)
    tip <- usable_peak * o$bracketHeight
    title_pt <- if (is.null(o$title) || nzchar(o$title)) cfg$titleSize + o$titleGap else 0
    labels_pt <- if (cfg$showXTick) {
      angle_radians <- cfg$xAngle * pi / 180
      cfg$xTickSize * (abs(cos(angle_radians)) + min(14, max(nchar(groups))) * abs(sin(angle_radians)) * 0.48)
    } else 0
    panel_pt <- max(36, height * 72 - sum(unlist(o$margins)[c(1, 3)]) - title_pt - labels_pt - 14 -
      if (nzchar(cfg$xLabel)) o$xLabelSize + 8 else 0)
    label_pt <- cfg$bracketTextSize * (if (cfg$labelStyle == "both") 2.65 else 1.35)
    tier <- integer(nrow(ann))
    for (i in seq_len(nrow(ann))) {
      prior <- seq_len(i - 1L)
      overlaps <- ann$xa[prior] <= ann$xb[i] & ann$xb[prior] >= ann$xa[i]
      tier[i] <- max(c(0L, tier[prior[overlaps]] + 1L))
    }
    # Reserve physical text height after scaling the axis. Reuse vertical
    # space for disjoint comparisons and keep longer overlapping spans above.
    layers <- max(tier) + 1
    label_fraction <- min(0.80 / layers, label_pt / panel_pt)
    label_gap <- usable_peak * cfg$bracketStep * as_num(cfg$bracketLabelGap, 0.18)
    step <- usable_peak * cfg$bracketStep
    fixed_clearance <- usable_peak * as_num(o$bracketGap, 0.05) + tip
    needed <- (usable_peak + fixed_clearance + layers * label_gap + (layers - 1) * tip) /
      (1 - layers * label_fraction)
    upper <- max(upper, needed * 1.03,
      (usable_peak + fixed_clearance + label_gap + (layers - 1) * step) / (1 - label_fraction))
    step <- max(step, min(label_fraction * upper + label_gap + tip,
      (upper * (1 - label_fraction) - usable_peak - fixed_clearance - label_gap) / max(1, layers - 1)))
    ann$line <- usable_peak + fixed_clearance + tier * step
    ann$tip <- ann$line - tip
    ann$lab <- ann$line + label_gap
    for (ends in list(c("xa", "xb", "line", "line"), c("xa", "xa", "line", "tip"), c("xb", "xb", "line", "tip"))) {
      segments <- ann[, ends]
      names(segments) <- c("x", "xend", "y", "yend")
      p <- p + ggplot2::geom_segment(data = segments, ggplot2::aes(x, y, xend = xend, yend = yend),
        inherit.aes = FALSE, linewidth = cfg$bracketWidth)
    }
    p <- p + ggplot2::geom_text(data = ann, ggplot2::aes(x = (xa + xb) / 2, y = lab, label = label),
      inherit.aes = FALSE, size = cfg$bracketTextSize / ggplot2::.pt, vjust = 0)
  }
  # An explicit maximum is in the original expression units.
  upper <- if (!is.null(o$yMax) && o$yMax > 0) {
    o$yMax / unit
  } else if (is.null(ann) || !nrow(ann)) {
    max(pretty(c(0, upper)))
  } else upper
  breaks <- pretty(c(0, upper))
  breaks <- breaks[breaks >= 0 & breaks <= upper]
  title <- o$title %||% gene
  y_label <- reference_y_label_expression(cfg$yLabel, cfg$referenceGene,
    as_bool(o$referenceItalic, TRUE))
  if (scientific && exponent != 0) y_label <- if (is.null(y_label)) bquote(times~10^.(exponent)) else bquote(paste(.(y_label), " (", times~10^.(exponent), ")"))
  angle <- cfg$xAngle
  p <- p + ggplot2::scale_x_continuous(breaks = pd$x, labels = if (cfg$wrapPlus) gsub("+", "+\n", groups, fixed = TRUE) else groups,
      expand = ggplot2::expansion(add = 0.55)) +
    ggplot2::scale_y_continuous(breaks = breaks, labels = scales::label_number(), expand = c(0, 0)) +
    ggplot2::coord_cartesian(ylim = c(0, upper)) +
    ggplot2::labs(title = if (nzchar(title)) title else NULL, x = rich_label_expression(cfg$xLabel), y = y_label) +
    ggplot2::theme_classic() + ggplot2::theme(
      plot.title = ggplot2::element_text(size = cfg$titleSize, hjust = 0.5, face = if (o$titleItalic) "bold.italic" else "bold",
        margin = ggplot2::margin(b = o$titleGap)),
      axis.title.x = ggplot2::element_text(size = o$xLabelSize, margin = ggplot2::margin(t = o$xLabelGap %||% 6)),
      axis.title.y = ggplot2::element_text(size = cfg$yLabelSize, margin = ggplot2::margin(r = o$yLabelGap %||% 8)),
      axis.text.x = if (cfg$showXTick) ggplot2::element_text(size = cfg$xTickSize, angle = angle,
        hjust = if (angle == 0) 0.5 else 1,
        vjust = if (angle == 0 || angle == 90) 0.5 else 1,
        margin = ggplot2::margin(t = o$xTickGap %||% 4)) else ggplot2::element_blank(),
      axis.text.y = ggplot2::element_text(size = cfg$yTickSize, margin = ggplot2::margin(r = o$yTickGap %||% 4)),
      axis.line.x = ggplot2::element_line(linewidth = o$axisXWidth),
      axis.line.y = ggplot2::element_line(linewidth = o$axisYWidth),
      axis.ticks = ggplot2::element_line(linewidth = o$tickWidth),
      axis.ticks.length = grid::unit(cfg$tickLength * if (o$ticksInward) -1 else 1, "pt"),
      plot.margin = do.call(ggplot2::margin, o$margins))
  list(plot = p, width = width, height = height)
}

enhanced_bar <- function(rows) {
  preview <- !is.null(cfg$previewGene)
  genes <- unique(vapply(rows, `[[`, character(1), "gene"))
  selected <- cfg$previewGene %||% cfg$singleGene
  if (!is.null(selected)) genes <- intersect(genes, selected)
  if (!length(genes)) stop("没有找到所选基因。")
  # Numeric prefix resolves collisions between sanitized names and Windows device names.
  stems <- vapply(genes, function(gene) {
    safe_name(gsub("[[:cntrl:]]", "_", gsub("\\", "_", gene, fixed = TRUE)))
  }, character(1))
  names <- paste0(seq_along(genes), "-", stems)
  format <- if (preview) "png" else cfg$format
  if (!format %in% c("png", "pdf", "svg", "tiff")) stop("不支持的图形导出格式。")
  files <- character()
  gene_rows <- vector("list", length(genes))
  gene_groups <- vector("list", length(genes))
  comparisons <- vector("list", length(genes))
  for (i in seq_along(genes)) {
    gene <- genes[[i]]
    s <- Filter(function(row) identical(row$gene, gene), rows)
    groups <- vapply(s, `[[`, character(1), "group")
    order <- match(intersect(c(unlist(cfg$barOptions$groups), groups), groups), groups)
    groups <- groups[order]; s <- s[order]
    gene_rows[[i]] <- s
    gene_groups[[i]] <- groups
    comparisons[i] <- list(if (!preview || cfg$showStats) group_tests(s, groups, gene,
      include_intervals = !preview) else NULL)
  }
  comparisons <- adjust_test_family(comparisons)
  descriptions <- unlist(gene_rows, recursive = FALSE)
  for (i in seq_along(genes)) {
    gene <- genes[[i]]
    s <- gene_rows[[i]]
    groups <- gene_groups[[i]]
    tests <- comparisons[[i]]
    fig <- draw_bar(s, gene, groups, tests)
    filename <- if (preview) "preview.png" else paste0(names[[i]], ".", format)
    save_figure(file.path(cfg$outputDir, filename), fig$plot, format, fig$width, fig$height, if (preview) 120 else cfg$dpi)
    files <- c(files, filename)
  }
  if (preview) return(invisible())
  write_report(descriptions, comparisons, cfg$barOptions$errorType)
  if (!cfg$showXTick) {
    order_rows <- do.call(rbind, lapply(genes, function(gene) {
      ordered <- Filter(function(row) identical(row$gene, gene), descriptions)
      data.frame(Gene = gene, Order = seq_along(ordered), Sample = vapply(ordered, `[[`, character(1), "group"))
    }))
    utils::write.csv(order_rows, file.path(cfg$outputDir, "sample-order.csv"), row.names = FALSE, fileEncoding = "UTF-8")
    files <- c(files, "sample-order.csv")
  }
  if (cfg$barOptions$zip) {
    ensure("zip")
    zip::zipr(file.path(cfg$outputDir, "qpcr-plots.zip"), c(files, "statistical_report.xlsx"),
      root = cfg$outputDir, include_directories = FALSE)
  }
}

if (!is.null(cfg$expression)) {
  rows <- expression_rows()
  if (identical(cfg$kind, "bar") && !is.null(cfg$barOptions)) {
    enhanced_bar(rows)
    message("[done] qPCR 绘图完成")
    quit(save = "no", status = 0)
  }
  gene_col <- "Gene"; group_col <- "Group_Name"; avg_col <- "Average"; sd_col <- "Stdev"
  rep_cols <- character()
  data <- do.call(rbind, lapply(rows, function(row) data.frame(Gene = row$gene,
    Group_Name = row$group, Average = row$average, Stdev = row$stdev %||% 0)))
} else {
  ensure("readxl")
  message("[data] 正在读取 qPCR 数据")
  if (!file.exists(cfg$filePath)) stop("找不到输入文件，请重新导入。")
  if (!dir.exists(cfg$outputDir)) dir.create(cfg$outputDir, recursive = TRUE)
  sheet <- if (nzchar(as.character(cfg$sheetName %||% ""))) cfg$sheetName else 1
  data <- as.data.frame(readxl::read_excel(cfg$filePath, sheet = sheet), stringsAsFactors = FALSE, check.names = FALSE)
  names(data) <- trimws(names(data))
  find_col <- function(candidates, required = TRUE) {
    hit <- candidates[candidates %in% names(data)]
    if (length(hit)) return(hit[[1]])
    if (required) stop(sprintf("数据中缺少必要列：%s", paste(candidates, collapse = " / ")))
    NULL
  }
  gene_col <- find_col(c("Gene", "gene", "基因"))
  group_col <- find_col(c("Group_Name", "Group", "group", "分组"))
  avg_col <- find_col(c("Average", "average", "Mean", "均值"))
  sd_col <- find_col(c("Stdev", "SD", "sd", "标准差"), FALSE)
  rep_cols <- grep("^Repeat", names(data), value = TRUE, ignore.case = TRUE)
  data[[gene_col]] <- as.character(data[[gene_col]])
  data[[group_col]] <- as.character(data[[group_col]])
  data[[avg_col]] <- suppressWarnings(as.numeric(data[[avg_col]]))
  if (!is.null(sd_col)) data[[sd_col]] <- suppressWarnings(as.numeric(data[[sd_col]])) else data$.__sd <- 0
  if (is.null(sd_col)) sd_col <- ".__sd"
  data <- data[!is.na(data[[avg_col]]) & nzchar(data[[gene_col]]) & nzchar(data[[group_col]]), , drop = FALSE]
  if (!nrow(data)) stop("没有可用于绘图的有效数据。")
}

if (identical(as.character(cfg$kind), "bar")) {
  message("[bar] 正在生成柱状图与统计汇总")
  output_prefix <- as.character(cfg$outputPrefix %||% "qpcr-barplot")
  format <- as.character(cfg$format %||% "png")
  selected_gene <- as.character(cfg$gene %||% "ALL")
  genes <- unique(data[[gene_col]])
  if (!identical(selected_gene, "ALL") && selected_gene %in% genes) genes <- selected_gene
  all_stats <- list()
  sample_order_rows <- list()

  fmt_p <- function(p) {
    if (is.na(p)) return("NA")
    if (p < 1e-4) return("P < 0.0001")
    if (p < 1e-3) return("P < 0.001")
    paste0("P = ", formatC(p, format = "f", digits = 3))
  }
  p_stars <- function(p) {
    if (is.na(p)) "NA" else if (p < 1e-4) "****" else if (p < 1e-3) "***" else if (p < 1e-2) "**" else if (p < 0.05) "*" else "ns"
  }
  label_for <- function(p) {
    s <- p_stars(p); style <- as.character(cfg$labelStyle %||% "p.signif")
    if (style == "both") paste0(s, "\n", fmt_p(p)) else if (style == "p") fmt_p(p) else s
  }
  pair_frame <- function(groups, gene) {
    mode <- as.character(cfg$sigMode %||% "vs_first")
    groups <- unique(groups)
    if (length(groups) < 2) return(data.frame(group1 = character(), group2 = character()))
    if (mode == "vs_first") return(data.frame(group1 = groups[[1]], group2 = groups[-1]))
    if (mode == "vs_last") return(data.frame(group1 = groups[-length(groups)], group2 = groups[[length(groups)]]))
    if (mode == "vs_control") {
      ctrl <- as.character(cfg$controlGroup %||% "")
      if (!ctrl %in% groups) return(data.frame(group1 = character(), group2 = character()))
      return(data.frame(group1 = ctrl, group2 = groups[groups != ctrl]))
    }
    if (mode == "adjacent") return(data.frame(group1 = groups[-length(groups)], group2 = groups[-1]))
    if (mode == "custom") {
      rows <- list(); pairs <- cfg$customPairs %||% list()
      for (p in pairs) {
        pg <- as.character(p$gene %||% "ALL")
        if (!pg %in% c("ALL", gene)) next
        g1 <- clean_group(p$control %||% ""); g2 <- clean_group(p$treatment %||% "")
        if (g1 %in% groups && g2 %in% groups && g1 != g2) rows[[length(rows) + 1]] <- data.frame(group1 = g1, group2 = g2)
      }
      if (length(rows)) return(do.call(rbind, rows))
      return(data.frame(group1 = character(), group2 = character()))
    }
    pr <- combn(groups, 2, simplify = FALSE)
    data.frame(group1 = vapply(pr, `[[`, character(1), 1), group2 = vapply(pr, `[[`, character(1), 2))
  }
  run_stats <- function(s, gene) {
    if (!as_bool(cfg$enableStats, TRUE)) return(data.frame())
    cmps <- pair_frame(s[[group_col]], gene)
    if (!nrow(cmps)) return(data.frame())
    groups <- unique(as.character(s[[group_col]]))
    values <- list()
    for (i in seq_len(nrow(s))) for (rc in rep_cols) {
      v <- suppressWarnings(as.numeric(s[[rc]][i])); if (is.finite(v)) values[[length(values) + 1]] <- data.frame(Group_Name = s[[group_col]][i], value = v)
    }
    if (!length(values)) return(data.frame())
    reps <- do.call(rbind, values)
    group_n <- tabulate(match(as.character(reps$Group_Name), groups), nbins = length(groups))
    all_groups_usable <- length(groups) >= 2 && all(group_n >= 2)
    ng <- length(groups); requested <- as.character(cfg$statTest %||% "auto")
    test <- if (requested == "auto") {
      if (as.character(cfg$sigMode %||% "") == "all" && ng >= 3 && all_groups_usable) "anova" else "t.test"
    } else requested
    if (as.character(cfg$sigMode %||% "") %in% c("custom", "vs_control") && test %in% c("anova", "kruskal.test")) test <- "t.test"
    rows <- list(); omnibus <- NA_real_; omnibus_method <- ""
    if (test %in% c("anova", "kruskal.test")) {
      if (all_groups_usable) {
        omnibus <- tryCatch(if (test == "anova") summary(aov(value ~ Group_Name, data = reps))[[1]][["Pr(>F)"]][1] else kruskal.test(value ~ Group_Name, data = reps)$p.value, error = function(e) NA_real_)
        omnibus_method <- if (test == "anova") "One-way ANOVA" else "Kruskal-Wallis"
      } else {
        omnibus_method <- if (test == "anova") "One-way ANOVA not run: every group requires n >= 2" else "Kruskal-Wallis not run: every group requires n >= 2"
      }
    }
    for (i in seq_len(nrow(cmps))) {
      g1 <- cmps$group1[i]; g2 <- cmps$group2[i]; a <- reps$value[reps$Group_Name == g1]; b <- reps$value[reps$Group_Name == g2]
      p <- NA_real_; method <- "n < 2"
      if (length(a) >= 2 && length(b) >= 2) {
        if (test == "anova" && !all_groups_usable) {
          method <- "Tukey HSD not run: every group requires n >= 2"
        } else {
          p <- tryCatch({
            if (test == "anova") {
              tk <- TukeyHSD(aov(value ~ Group_Name, data = reps))$Group_Name
              hit <- rownames(tk) %in% c(paste(g2, g1, sep = "-"), paste(g1, g2, sep = "-")); if (any(hit)) tk[which(hit)[1], "p adj"] else NA_real_
            } else if (test %in% c("wilcox.test", "kruskal.test")) wilcox.test(a, b, exact = FALSE)$p.value else t.test(a, b, var.equal = FALSE)$p.value
          }, error = function(e) NA_real_)
          method <- if (test == "anova") "Tukey HSD" else if (test %in% c("wilcox.test", "kruskal.test")) "Wilcoxon" else "Welch t-test"
        }
      }
      rows[[length(rows) + 1]] <- data.frame(Gene = gene, group1 = g1, group2 = g2, n1 = length(a), n2 = length(b), mean1 = mean(a), mean2 = mean(b), p_raw = p, omnibus_p = omnibus, omnibus_method = omnibus_method, test_method = method, stringsAsFactors = FALSE)
    }
    st <- do.call(rbind, rows)
    if (test == "anova" && !is.na(omnibus)) { st$p_adj <- st$p_raw; st$adj_method <- "Tukey" } else { method <- as.character(cfg$pAdjustMethod %||% "holm"); st$p_adj <- if (method == "none") st$p_raw else p.adjust(st$p_raw, method = method); st$adj_method <- method }
    st$sig <- !is.na(st$p_adj) & st$p_adj < 0.05; st$label <- vapply(st$p_adj, label_for, character(1)); st$p_fmt <- vapply(st$p_adj, fmt_p, character(1)); st$stars <- vapply(st$p_adj, p_stars, character(1)); st
  }
  build_annotations <- function(stats, pd, y_upper) {
    if (!as_bool(cfg$enableStats, TRUE) || !as_bool(cfg$showStats, TRUE) || !nrow(stats)) return(data.frame())
    st <- stats
    if (!as_bool(cfg$showNs, TRUE)) st <- st[st$sig, , drop = FALSE]
    if (!nrow(st)) return(data.frame())
    lvls <- as.character(pd$Group_Name)
    st$x1 <- match(st$group1, lvls); st$x2 <- match(st$group2, lvls)
    st <- st[is.finite(st$x1) & is.finite(st$x2) & st$x1 != st$x2, , drop = FALSE]
    if (!nrow(st)) return(data.frame())
    st <- st[order(abs(st$x2 - st$x1), st$x1), , drop = FALSE]
    gap <- y_upper * 0.05; step <- y_upper * as_num(cfg$bracketStep, 0.12); drop <- y_upper * 0.025
    data_max <- max(pd$ymax, na.rm = TRUE); base <- data_max + gap
    st$y_line <- base + (seq_len(nrow(st)) - 1) * step
    st$y_tip <- st$y_line - drop
    lab_gap <- as_num(cfg$bracketLabelGap, 0.18)
    st$y_lab <- ifelse(st$stars == "ns", st$y_line + step * lab_gap, st$y_line + step * lab_gap * 0.1)
    st$xa <- pmin(st$x1, st$x2); st$xb <- pmax(st$x1, st$x2)
    st
  }

  for (gene in genes) {
    s <- data[data[[gene_col]] == gene, , drop = FALSE]
    s[[group_col]] <- factor(s[[group_col]], levels = unique(s[[group_col]]))
    top_value <- max(s[[avg_col]] + s[[sd_col]], na.rm = TRUE)
    use_sci <- as_bool(cfg$scientificNotation, TRUE) && top_value > 0 && ((all(sprintf("%.1f", s[[avg_col]] + s[[sd_col]]) == "0.0")) || top_value >= 100)
    exponent <- if (use_sci) floor(log10(top_value)) else 0
    factor_value <- if (use_sci) 10^(-exponent) else 1
    s$y <- s[[avg_col]] * factor_value; s$err <- s[[sd_col]] * factor_value; s$ymax <- s$y + s$err
    groups <- as.character(s[[group_col]])
    sample_order <- unique(groups)
    sample_order_rows[[length(sample_order_rows) + 1L]] <- data.frame(
      Gene = gene,
      Order = seq_along(sample_order),
      Sample = sample_order,
      stringsAsFactors = FALSE
    )
    pd <- data.frame(Group_Name = factor(if (as_bool(cfg$wrapPlus, FALSE)) wrap_plus(groups) else groups, levels = if (as_bool(cfg$wrapPlus, FALSE)) wrap_plus(groups) else groups), y = s$y, ymax = s$ymax)
    stats <- run_stats(s, gene)
    show_ns <- as_bool(cfg$showNs, TRUE)
    if (nrow(stats) && !show_ns) stats <- stats[stats$sig, , drop = FALSE]
    if (nrow(stats)) all_stats[[length(all_stats) + 1]] <- stats
    top0 <- max(pd$ymax, na.rm = TRUE); if (!is.finite(top0) || top0 <= 0) top0 <- 1
    ys_pre <- nice_y(top0 * 1.05)
    ann <- build_annotations(stats, pd, ys_pre$upper)
    top_final <- top0; if (nrow(ann)) top_final <- max(top_final, max(ann$y_lab, na.rm = TRUE))
    ys <- nice_y(top_final * 1.05)
    auto_bar_width <- if (nrow(s) <= 4) 0.6 else if (nrow(s) <= 8) 0.5 else max(0.35, 4.5 / nrow(s))
    requested_bar_width <- as_num(cfg$barWidth, 0)
    bar_width <- if (requested_bar_width > 0) requested_bar_width else auto_bar_width
    p <- ggplot2::ggplot(pd, ggplot2::aes(x = Group_Name, y = y)) +
      ggplot2::geom_col(width = bar_width, fill = as.character(cfg$barFill %||% "#0000ff"), colour = as.character(cfg$barBorder %||% "black"), linewidth = as_num(cfg$barBorderWidth, 0.3)) +
      ggplot2::geom_linerange(ggplot2::aes(ymin = y, ymax = ymax), linewidth = as_num(cfg$errorWidth, 0.5), colour = as.character(cfg$errorColor %||% "black"))
    if (as_num(cfg$errorCap, 0.15) > 0) p <- p + ggplot2::geom_errorbar(ggplot2::aes(ymin = ymax, ymax = ymax), width = as_num(cfg$errorCap, 0.15), linewidth = as_num(cfg$errorWidth, 0.5), colour = as.character(cfg$errorColor %||% "black"))
    if (as_bool(cfg$showRawPoints, FALSE) && length(rep_cols)) {
      pts <- do.call(rbind, lapply(rep_cols, function(rc) data.frame(Group_Name = groups, value = suppressWarnings(as.numeric(s[[rc]])) * factor_value)))
      pts <- pts[is.finite(pts$value), , drop = FALSE]
      if (nrow(pts)) p <- p + ggplot2::geom_point(data = pts, ggplot2::aes(x = Group_Name, y = value), position = ggplot2::position_jitter(width = 0.08, seed = 42), size = 1.6, colour = "black", alpha = 0.8)
    }
    if (nrow(ann)) p <- p + ggplot2::geom_segment(data = ann, ggplot2::aes(x = xa, xend = xb, y = y_line, yend = y_line), inherit.aes = FALSE, linewidth = as_num(cfg$bracketWidth, 0.35), colour = "black", lineend = "square") + ggplot2::geom_segment(data = ann, ggplot2::aes(x = xa, xend = xa, y = y_line, yend = y_tip), inherit.aes = FALSE, linewidth = as_num(cfg$bracketWidth, 0.35), colour = "black", lineend = "square") + ggplot2::geom_segment(data = ann, ggplot2::aes(x = xb, xend = xb, y = y_line, yend = y_tip), inherit.aes = FALSE, linewidth = as_num(cfg$bracketWidth, 0.35), colour = "black", lineend = "square") + ggplot2::geom_text(data = ann, ggplot2::aes(x = (xa + xb) / 2, y = y_lab, label = label), inherit.aes = FALSE, size = as_num(cfg$bracketTextSize, 6), vjust = 0, colour = "black")
    y_label <- as.character(cfg$yLabel %||% "Relative expression")
    if (use_sci) y_label <- paste0(y_label, " (×10^", exponent, ")")
    x_label <- as.character(cfg$xLabel %||% "")
    x_theme <- if (as_bool(cfg$showXTick, FALSE)) ggplot2::element_text(size = as_num(cfg$xTickSize, 9), angle = as_num(cfg$xAngle, 45), hjust = as_num(cfg$xHjust, 1), vjust = as_num(cfg$xVjust, 1), margin = ggplot2::margin(t = 4)) else ggplot2::element_blank()
    p <- p + ggplot2::scale_y_continuous(limits = c(0, ys$upper), breaks = ys$breaks, expand = c(0, 0), labels = scales::label_number(accuracy = 0.01)) + ggplot2::labs(x = rich_label_expression(x_label), y = reference_y_label_expression(y_label, cfg$referenceGene, as_bool(cfg$barOptions$referenceItalic, TRUE)), title = gene) + ggplot2::theme_classic() + ggplot2::theme(plot.title = ggplot2::element_text(hjust = 0.5, size = as_num(cfg$titleSize, 26), vjust = as_num(cfg$titleVjust, 1), face = "bold.italic"), axis.title.x = ggplot2::element_text(size = as_num(cfg$xTickSize, 9), margin = ggplot2::margin(t = 8)), axis.title.y = ggplot2::element_text(size = as_num(cfg$yLabelSize, 15), margin = ggplot2::margin(r = 8)), axis.text.y = ggplot2::element_text(size = as_num(cfg$yTickSize, 13), margin = ggplot2::margin(r = 4)), axis.text.x = x_theme, axis.line = ggplot2::element_line(linewidth = as_num(cfg$axisWidth, 0.5), colour = "black"), axis.ticks = ggplot2::element_line(linewidth = as_num(cfg$axisWidth, 0.5), colour = "black"), axis.ticks.length = grid::unit(as_num(cfg$tickLength, 3), "pt"), plot.margin = ggplot2::margin(20, 15, 10, 10))
    out <- file.path(cfg$outputDir, paste0(safe_name(gene), ".", format))
    sz <- smart_size(nrow(s), nrow(ann))
    ggplot2::ggsave(out, p, width = sz$w, height = sz$h, dpi = as_num(cfg$dpi, 300), device = if (format == "pdf") "pdf" else if (format == "svg") "svg" else "png")
    message(sprintf("[save] %s", basename(out)))
  }
  stats_name <- safe_name(as.character(cfg$sigFile %||% "statistical_analysis_summary.csv")); if (!nzchar(stats_name)) stats_name <- "statistical_analysis_summary.csv"
  if (length(all_stats)) utils::write.csv(do.call(rbind, all_stats), file.path(cfg$outputDir, stats_name), row.names = FALSE, fileEncoding = "UTF-8") else utils::write.csv(data.frame(), file.path(cfg$outputDir, stats_name), row.names = FALSE)
  if (!as_bool(cfg$showXTick, FALSE) && length(sample_order_rows)) {
    order_path <- file.path(cfg$outputDir, paste0(output_prefix, "-sample-order.csv"))
    utils::write.csv(do.call(rbind, sample_order_rows), order_path, row.names = FALSE, fileEncoding = "UTF-8")
    message(sprintf("[save] %s", basename(order_path)))
  }
} else {
  message("[heatmap] 正在计算 Z-score 并生成热图")
  output_prefix <- as.character(cfg$outputPrefix %||% "qpcr-heatmap")
  format <- as.character(cfg$format %||% "png")
  genes <- unique(data[[gene_col]]); groups <- unique(data[[group_col]])
  mat <- matrix(NA_real_, nrow = length(genes), ncol = length(groups), dimnames = list(genes, groups))
  for (i in seq_len(nrow(data))) mat[as.character(data[[gene_col]][i]), as.character(data[[group_col]][i])] <- data[[avg_col]][i]
  label_mat <- mat
  scale_mode <- as.character(cfg$heatmapScale %||% "row")
  matrix_rows <- rownames(mat); matrix_cols <- colnames(mat)
  if (scale_mode == "row") mat <- t(apply(mat, 1, function(x) if (sd(x, na.rm = TRUE) == 0 || is.na(sd(x, na.rm = TRUE))) rep(0, length(x)) else as.numeric(scale(x))))
  if (scale_mode == "column") mat <- apply(mat, 2, function(x) if (sd(x, na.rm = TRUE) == 0 || is.na(sd(x, na.rm = TRUE))) rep(0, length(x)) else as.numeric(scale(x)))
  dimnames(mat) <- list(matrix_rows, matrix_cols)
  if (as_bool(cfg$useGeneClusters, FALSE)) {
    clusters <- cfg$geneClusters %||% list(); ordered <- unlist(clusters, use.names = FALSE); ordered <- ordered[ordered %in% rownames(mat)]; if (length(ordered)) { genes <- unique(ordered); mat <- mat[genes, , drop = FALSE]; label_mat <- label_mat[genes, , drop = FALSE] }
  }
  if (as_bool(cfg$heatmapClusterRows, FALSE) && nrow(mat) > 2) {
    row_cluster_mat <- mat
    row_cluster_mat[!is.finite(row_cluster_mat)] <- 0
    row_order <- order.dendrogram(as.dendrogram(hclust(dist(row_cluster_mat))))
    mat <- mat[row_order, , drop = FALSE]
    label_mat <- label_mat[row_order, , drop = FALSE]
  }
  if (as_bool(cfg$heatmapClusterCols, FALSE) && ncol(mat) > 2) {
    col_cluster_mat <- mat
    col_cluster_mat[!is.finite(col_cluster_mat)] <- 0
    col_order <- order.dendrogram(as.dendrogram(hclust(dist(t(col_cluster_mat)))))
    mat <- mat[, col_order, drop = FALSE]
    label_mat <- label_mat[, col_order, drop = FALSE]
  }
  grid <- expand.grid(row = rownames(mat), col = colnames(mat), stringsAsFactors = FALSE); grid$value <- as.vector(mat); grid$label <- as.vector(label_mat[rownames(mat), colnames(mat)]); grid$label_colour <- ifelse(abs(grid$value) > 0.85 * as_num(cfg$zlim, 2), "white", "grey10"); grid$row <- factor(grid$row, levels = rev(rownames(mat))); grid$col <- factor(if (as_bool(cfg$wrapPlus, FALSE)) wrap_plus(grid$col) else grid$col, levels = if (as_bool(cfg$wrapPlus, FALSE)) wrap_plus(colnames(mat)) else colnames(mat))
  legend_position <- as.character(cfg$legendPosition %||% "right")
  if (!legend_position %in% c("right", "bottom", "none")) legend_position <- "right"
  x_theme <- if (as_bool(cfg$showColNames, TRUE)) ggplot2::element_text(size = as_num(cfg$xTickSize, 9), angle = as_num(cfg$xAngle, 45), hjust = as_num(cfg$xHjust, 1), margin = ggplot2::margin(t = 4)) else ggplot2::element_blank()
  y_theme <- if (as_bool(cfg$showRowNames, TRUE)) ggplot2::element_text(size = as_num(cfg$yTickSize, 9), face = if (as_bool(cfg$rowLabelItalic, TRUE)) "bold.italic" else "plain") else ggplot2::element_blank()
  p <- ggplot2::ggplot(grid, ggplot2::aes(x = col, y = row, fill = value)) + ggplot2::geom_tile(colour = as.character(cfg$tileBorder %||% "#FFFFFF"), linewidth = as_num(cfg$tileBorderWidth, 0.25)) + ggplot2::scale_fill_gradientn(colors = heatmap_palette_colors(cfg$heatmapPalette), limits = c(-as_num(cfg$zlim, 2), as_num(cfg$zlim, 2)), oob = scales::squish, na.value = "grey95") + ggplot2::labs(x = rich_label_expression(as.character(cfg$xLabel %||% "")), y = rich_label_expression(as.character(cfg$yLabel %||% "")), fill = as.character(cfg$legendTitle %||% "Z-score"), title = rich_label_expression(as.character(cfg$heatmapTitle %||% ""))) + ggplot2::theme_minimal(base_size = as_num(cfg$baseSize, 10)) + ggplot2::theme(panel.grid = ggplot2::element_blank(), axis.text.x = x_theme, axis.text.y = y_theme, axis.title.x = ggplot2::element_text(size = as_num(cfg$axisTitleSize, 11), margin = ggplot2::margin(t = 8)), axis.title.y = ggplot2::element_text(size = as_num(cfg$axisTitleSize, 11), margin = ggplot2::margin(r = 8)), legend.position = legend_position, plot.margin = ggplot2::margin(8, 8, 8, 8))
  if (as_bool(cfg$showCellValues, FALSE)) p <- p + ggplot2::geom_text(ggplot2::aes(label = sprintf("%.2f", label), colour = label_colour), size = as_num(cfg$cellTextSize, 5), fontface = if (as_bool(cfg$cellTextBold, TRUE)) "bold" else "plain") + ggplot2::scale_colour_identity()
  if (!is.null(cfg$previewGene)) {
    save_figure(file.path(cfg$outputDir, "preview.png"), p, "png", cfg$width, cfg$height, 120)
    quit(save = "no", status = 0)
  }
  export_png <- as_bool(cfg$exportPng, format == "png"); export_pdf <- as_bool(cfg$exportPdf, format == "pdf"); if (!export_png && !export_pdf && format %in% c("png", "pdf")) { export_png <- format == "png"; export_pdf <- format == "pdf" }
  if (export_png) { out <- file.path(cfg$outputDir, paste0(output_prefix, ".png")); ggplot2::ggsave(out, p, width = as_num(cfg$pngWidth, 4), height = as_num(cfg$pngHeight, 2), dpi = as_num(cfg$pngDpi, 300), device = "png"); message(sprintf("[save] %s", basename(out))) }
  if (export_pdf) { out <- file.path(cfg$outputDir, paste0(output_prefix, ".pdf")); ggplot2::ggsave(out, p, width = as_num(cfg$pdfWidth, 7), height = as_num(cfg$pdfHeight, 6), device = "pdf"); message(sprintf("[save] %s", basename(out))) }
  if (identical(format, "svg") && !export_png && !export_pdf) { out <- file.path(cfg$outputDir, paste0(output_prefix, ".svg")); ggplot2::ggsave(out, p, width = as_num(cfg$width, 7), height = as_num(cfg$height, 6), device = "svg"); message(sprintf("[save] %s", basename(out))) }
  utils::write.csv(data.frame(Gene = rownames(mat)), file.path(cfg$outputDir, paste0(output_prefix, "-row-order.csv")), row.names = FALSE, fileEncoding = "UTF-8")
  if (!as_bool(cfg$showColNames, TRUE)) {
    order_path <- file.path(cfg$outputDir, paste0(output_prefix, "-sample-order.csv"))
    utils::write.csv(data.frame(Order = seq_along(colnames(mat)), Sample = colnames(mat)), order_path, row.names = FALSE, fileEncoding = "UTF-8")
    message(sprintf("[save] %s", basename(order_path)))
  }
}
message("[done] qPCR 绘图完成")

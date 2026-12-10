import { describe, expect, it } from "vitest";
import {
  buildCompareClusterMatrix,
  estimateEnrichrBatch,
  hasEnsemblLikeIds,
  parseGeneEntries,
  parseMultiClusterTable,
  samplePaletteColor,
} from "./enrichr-model.js";
import type { EnrichrRunResult } from "../../lib/contracts/generated/rnaseq/EnrichrRunResult.js";

describe("enrichr-model", () => {
  it("parses crisp and fuzzy weighted gene lists without duplicate symbols", () => {
    const parsed = parseGeneEntries("TP53\nBRCA1,0.85\ntp53\nMYC; EGFR\n");
    expect(parsed).toEqual(["TP53", "BRCA1,0.85", "MYC", "EGFR"]);
  });

  it("parses multi-cluster tables skipping optional headers", () => {
    const clusters = parseMultiClusterTable(
      "Cluster\tGene\nUp\tTP53\nUp\tMYC\nDown\tBRCA1\n",
    );
    expect(clusters.map((c) => c.name)).toEqual(["Up", "Down"]);
    expect(clusters[0].genes).toEqual(["TP53", "MYC"]);
    expect(clusters[1].genes).toEqual(["BRCA1"]);
  });

  it("builds aligned multi-cluster matrix with fallback when nothing meets strict padj", () => {
    const run: EnrichrRunResult = {
      v: 1,
      taskId: 1,
      status: "done",
      portal: "enrichr",
      libraries: ["KEGG_2021_Human"],
      usedBackground: false,
      backgroundId: null,
      backgroundGeneCount: 0,
      savedDir: null,
      createdAtMs: 1,
      error: null,
      maxTermsPerLibrary: 0,
      sourceLabel: null,
      cacheKey: null,
      cacheHits: 0,
      clusters: [
        {
          clusterId: "c1",
          clusterName: "Cluster A",
          inputGeneCount: 4,
          submittedGenes: ["TP53", "MYC"],
          userListId: 1,
          shortId: "s1",
          shareUrl: null,
          usedBackground: false,
          terms: [
            {
              library: "KEGG_2021_Human",
              rank: 1,
              termName: "p53 signaling",
              pValue: 0.02,
              adjustedPValue: 0.12,
              oddsRatio: 15,
              oddsRatioInfinite: false,
              combinedScore: 40,
              combinedScoreInfinite: false,
              overlapCount: 2,
              termSize: null,
              overlapGenes: ["TP53", "MYC"],
              oldPValue: 0,
              oldAdjustedPValue: 0,
              geneRatio: 0.5,
            },
          ],
        },
        {
          clusterId: "c2",
          clusterName: "Cluster B",
          inputGeneCount: 2,
          submittedGenes: ["EGFR"],
          userListId: 2,
          shortId: "s2",
          shareUrl: null,
          usedBackground: false,
          terms: [
            {
              library: "KEGG_2021_Human",
              rank: 1,
              termName: "p53 signaling",
              pValue: 0.04,
              adjustedPValue: 0.2,
              oddsRatio: 0,
              oddsRatioInfinite: true,
              combinedScore: 25,
              combinedScoreInfinite: false,
              overlapCount: 1,
              termSize: null,
              overlapGenes: ["EGFR"],
              oldPValue: 0,
              oldAdjustedPValue: 0,
              geneRatio: 0.5,
            },
          ],
        },
      ],
    };

    const matrix = buildCompareClusterMatrix(run, {
      padjCutoff: 0.05,
      topN: 5,
      metric: "combined_score",
    });
    expect(matrix.usedFallbackCutoff).toBe(true);
    expect(matrix.rows.length).toBe(1);
    expect(matrix.rows[0].clustersHit).toBe(2);
    expect(samplePaletteColor("viridis", 0.5)).toMatch(/^rgb\(/);
  });

  it("detects raw Ensembl gene IDs vs official gene symbols", () => {
    expect(
      hasEnsemblLikeIds([
        {
          id: "c1",
          name: "Cluster1",
          source: "custom",
          genes: ["ENSG00000141510", "ENSG00000136997", "ENSG00000012048", "TP53"],
          description: "",
          userListId: null,
          shortId: null,
        },
      ]),
    ).toBe(true);
    expect(
      hasEnsemblLikeIds([
        {
          id: "c2",
          name: "Cluster2",
          source: "custom",
          genes: ["TP53", "MYC", "BRCA1", "EGFR"],
          description: "",
          userListId: null,
          shortId: null,
        },
      ]),
    ).toBe(false);
  });

  it("estimates query count and duration for cluster x library batches", () => {
    const est = estimateEnrichrBatch(3, 230, 250);
    expect(est.totalQueries).toBe(690);
    expect(est.estimatedSeconds).toBeGreaterThan(300);
    expect(estimateEnrichrBatch(0, 10, 150)).toEqual({ totalQueries: 0, estimatedSeconds: 0 });
  });
});

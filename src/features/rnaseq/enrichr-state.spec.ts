import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  libraries: vi.fn(),
  listMatrixFiles: vi.fn(),
  loadLatest: vi.fn(),
  importMatrixCsv: vi.fn(),
  genemap: vi.fn(),
  enrichrRun: vi.fn(),
  localRun: vi.fn(),
  toast: vi.fn(),
  runDir: "",
}));

vi.mock("../../app/state.svelte", () => ({ app: { language: "en", tasks: [] }, pushToast: mocks.toast }));
vi.mock("../../app/i18n.svelte", () => ({
  localizeErrorMessage: (message: string) => message,
  t: (key: string) => key,
}));
vi.mock("../../app/tauri.js", () => ({ openPath: vi.fn(), tasksCancel: vi.fn(), tasksList: vi.fn() }));
vi.mock("./client.js", () => ({
  RNASEQ_WIRE_VERSION: 1,
  defaultOutputBase: vi.fn(),
  pickOpenDir: vi.fn(),
  pickOpenFile: vi.fn(),
  pickSaveFile: vi.fn(),
  rnaseqEnrichrExportOfficialTsv: vi.fn(),
  rnaseqEnrichrExportTable: vi.fn(),
  rnaseqEnrichrExportXlsx: vi.fn(),
  rnaseqEnrichrExtractDeClusters: vi.fn(),
  rnaseqEnrichrGenemap: mocks.genemap,
  rnaseqEnrichrImportMatrixCsv: mocks.importMatrixCsv,
  rnaseqEnrichrInspectList: vi.fn(),
  rnaseqEnrichrLibraries: mocks.libraries,
  rnaseqEnrichrListMatrixFiles: mocks.listMatrixFiles,
  rnaseqEnrichrLoadLatest: mocks.loadLatest,
  rnaseqEnrichrPlotR: vi.fn(),
  rnaseqEnrichrRun: mocks.enrichrRun,
  rnaseqLocalEnrichRun: mocks.localRun,
}));
vi.mock("./state.svelte", () => ({
  currentRunDirCandidate: () => mocks.runDir,
  rnaseq: { config: { gene_clusters: {} }, deSummary: [] },
}));

import { enrichrState, importMatrixCsvPath, lookupGenemap, runEnrichmentAnalysis, runLocalEnrichment, syncEnrichmentForRunDir } from "./enrichr-state.svelte";

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}

const cluster = { id: "c1", name: "cluster", source: "custom" as const, genes: ["TP53"], description: null, userListId: null, shortId: null };

beforeEach(() => {
  mocks.runDir = "";
  for (const mock of [mocks.libraries, mocks.listMatrixFiles, mocks.loadLatest, mocks.importMatrixCsv, mocks.genemap, mocks.enrichrRun, mocks.localRun, mocks.toast]) mock.mockReset();
  enrichrState.portal = "enrichr";
  enrichrState.catalog = null;
  enrichrState.catalogPhase = "idle";
  enrichrState.clusters = [cluster];
  enrichrState.selectedLibraries = ["GO_Biological_Process_2025"];
  enrichrState.backgroundGenes = [];
  enrichrState.backgroundSourceLabel = "";
  enrichrState.status = "idle";
  enrichrState.logs = [];
  enrichrState.result = null;
  enrichrState.loadedRunDir = "";
  enrichrState.localComparison = "comparison";
  enrichrState.localStatus = "idle";
  enrichrState.localLogs = [];
  enrichrState.localResult = null;
  enrichrState.genemapGene = "";
  enrichrState.genemapResult = null;
  enrichrState.genemapPhase = "idle";
});

describe("Enrichr stale request isolation", () => {
  it("resets stale run states when the candidate directory changes before sync", async () => {
    const online = deferred<any>();
    const local = deferred<any>();
    mocks.runDir = "run-a";
    mocks.enrichrRun.mockReturnValue(online.promise);
    mocks.localRun.mockReturnValue(local.promise);
    const onlineTask = runEnrichmentAnalysis();
    const localTask = runLocalEnrichment();
    mocks.runDir = "run-b";
    online.resolve({ status: "done", clusters: [] });
    local.resolve({ status: "done", terms: [] });

    await Promise.all([onlineTask, localTask]);
    expect(enrichrState.result).toBeNull();
    expect(enrichrState.status).toBe("idle");
    expect(enrichrState.localResult).toBeNull();
    expect(enrichrState.localStatus).toBe("idle");
  });

  it("ignores online and local run responses after changing run directories", async () => {
    const online = deferred<any>();
    const local = deferred<any>();
    mocks.runDir = "run-a";
    mocks.enrichrRun.mockReturnValue(online.promise);
    mocks.localRun.mockReturnValue(local.promise);
    const onlineTask = runEnrichmentAnalysis();
    const localTask = runLocalEnrichment();
    mocks.runDir = "run-b";
    mocks.loadLatest.mockResolvedValue(null);
    mocks.listMatrixFiles.mockResolvedValue([]);
    await syncEnrichmentForRunDir("run-b");
    online.resolve({ status: "done", clusters: [] });
    local.resolve({ status: "done", terms: [] });
    await Promise.all([onlineTask, localTask]);
    expect(enrichrState.result).toBeNull();
    expect(enrichrState.status).toBe("idle");
    expect(enrichrState.localResult).toBeNull();
    expect(enrichrState.localStatus).toBe("idle");
  });

  it("invalidates gene map responses on run directory changes", async () => {
    const response = deferred<any>();
    mocks.genemap.mockReturnValue(response.promise);
    const task = lookupGenemap("TP53");
    mocks.loadLatest.mockResolvedValue(null);
    mocks.listMatrixFiles.mockResolvedValue([]);
    await syncEnrichmentForRunDir("run-b");
    response.resolve({ gene: "TP53", libraries: [] });
    await task;
    expect(enrichrState.genemapResult).toBeNull();
    expect(enrichrState.genemapPhase).toBe("idle");
  });

  it("keeps the newest gene map query when responses finish out of order", async () => {
    const oldResponse = deferred<any>();
    const newResponse = deferred<any>();
    mocks.genemap.mockReturnValueOnce(oldResponse.promise).mockReturnValueOnce(newResponse.promise);
    const oldQuery = lookupGenemap("OLD");
    const newQuery = lookupGenemap("NEW");
    newResponse.resolve({ gene: "NEW" });
    await newQuery;
    oldResponse.resolve({ gene: "OLD" });
    await oldQuery;
    expect(enrichrState.genemapGene).toBe("NEW");
    expect(enrichrState.genemapResult).toEqual({ gene: "NEW" });
  });

  it("keeps the newest same run forced sync result", async () => {
    const first = deferred<any>();
    const second = deferred<any>();
    mocks.loadLatest.mockReturnValueOnce(first.promise).mockReturnValueOnce(second.promise);
    mocks.listMatrixFiles.mockResolvedValue([]);
    const oldSync = syncEnrichmentForRunDir("run-a");
    const newSync = syncEnrichmentForRunDir("run-a", true);
    second.resolve({ sourceLabel: "new" });
    await newSync;
    first.resolve({ sourceLabel: "old" });
    await oldSync;
    expect(enrichrState.result?.sourceLabel).toBe("new");
  });

  it("ignores an old portal catalog response", async () => {
    const oldCatalog = deferred<any>();
    const newCatalog = deferred<any>();
    mocks.libraries.mockReturnValueOnce(oldCatalog.promise).mockReturnValueOnce(newCatalog.promise);
    enrichrState.portal = "enrichr";
    const oldLoad = import("./enrichr-state.svelte").then(({ loadEnrichrCatalog }) => loadEnrichrCatalog());
    enrichrState.portal = "fly_enrichr";
    const newLoad = import("./enrichr-state.svelte").then(({ loadEnrichrCatalog }) => loadEnrichrCatalog());
    newCatalog.resolve({ libraries: [{ libraryName: "new" }], categories: [] });
    await newLoad;
    oldCatalog.resolve({ libraries: [{ libraryName: "old" }], categories: [] });
    await oldLoad;
    expect(enrichrState.catalog?.libraries[0]?.libraryName).toBe("new");
  });

  it("ignores late matrix imports after a run switch", async () => {
    const response = deferred<any>();
    mocks.importMatrixCsv.mockReturnValue(response.promise);
    const task = importMatrixCsvPath("matrix.csv");
    mocks.loadLatest.mockResolvedValue(null);
    mocks.listMatrixFiles.mockResolvedValue([]);
    await syncEnrichmentForRunDir("run-b");
    response.resolve({ clusters: [{ ...cluster, name: "stale" }], sourceName: "stale.csv", totalGenes: 1 });
    await task;
    expect(enrichrState.clusters).toEqual([]);
  });
});

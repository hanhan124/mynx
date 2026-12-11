<script lang="ts">
  import IconArrowLeft from "@tabler/icons-svelte/icons/arrow-left";
  import IconArrowRight from "@tabler/icons-svelte/icons/arrow-right";
  import IconCheck from "@tabler/icons-svelte/icons/check";
  import IconDownload from "@tabler/icons-svelte/icons/download";
  import IconFileImport from "@tabler/icons-svelte/icons/file-import";
  import IconFolderPlus from "@tabler/icons-svelte/icons/folder-plus";
  import IconGripVertical from "@tabler/icons-svelte/icons/grip-vertical";
  import IconLayersIntersect from "@tabler/icons-svelte/icons/layers-intersect";
  import IconLayoutKanban from "@tabler/icons-svelte/icons/layout-kanban";
  import IconPencil from "@tabler/icons-svelte/icons/pencil";
  import IconPlus from "@tabler/icons-svelte/icons/plus";
  import IconRefresh from "@tabler/icons-svelte/icons/refresh";
  import IconRotate2 from "@tabler/icons-svelte/icons/rotate-2";
  import IconSearch from "@tabler/icons-svelte/icons/search";
  import IconSliders from "@tabler/icons-svelte/icons/adjustments-horizontal";
  import IconSparkles from "@tabler/icons-svelte/icons/sparkles";
  import IconTable from "@tabler/icons-svelte/icons/table";
  import IconTrash from "@tabler/icons-svelte/icons/trash";
  import IconUpload from "@tabler/icons-svelte/icons/upload";
  import IconUsersGroup from "@tabler/icons-svelte/icons/users-group";
  import IconX from "@tabler/icons-svelte/icons/x";
  import { onDestroy } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import { t } from "../../app/i18n.svelte";
  import { pushToast } from "../../app/state.svelte";
  import Switch from "../../components/Switch.svelte";
  import CopyableText from "../../components/CopyableText.svelte";
  import InfoTip from "../../components/InfoTip.svelte";
  import type { CountRounding } from "../../lib/contracts/generated/rnaseq/CountRounding.js";
  import type { DuplicateGenes } from "../../lib/contracts/generated/rnaseq/DuplicateGenes.js";
  import { confirmDialog, pickOpenFile } from "./client.js";
  import {
    GROUP_COLORS,
    MATRIX_FORMATS,
    baseName,
    formatReadCount,
    inferGroupsFromSamples,
    parsePastedColumn,
    previewBatchRename,
    replicationRegimeOf,
    type BatchRenameRule,
  } from "./model.js";
  import {
    addBatch,
    allSamples,
    appliedFormatLabel,
    applyAutoGroups,
    applySampleLabels,
    assignSample,
    batchAssignBatch,
    batchAssignSamples,
    batchUnassignSamples,
    clearSampleLabels,
    comparisonsUsingGroup,
    createGroupWithSamples,
    createIndividualGroups,
    exportSampleSheetToDialog,
    goStep,
    importCounts,
    importSampleSheetFromDialog,
    importWarnings,
    moveGroupOrder,
    poolSamples,
    removeBatch,
    removeGroup,
    renameBatch,
    renameGroup,
    reorderGroup,
    reorderSampleInGroup,
    rnaseq,
    setSampleBatch,
    unassignSample,
    updateConfig,
  } from "./state.svelte";

  /**
   * Stage 1 — Data & Samples (Unified Pre-flight QC + colData Sample Sheet).
   * Combines matrix import, cleaning controls, sample display labels, grouping,
   * group ordering, and batch assignment into one coherent workbench.
   */

  const cfg = $derived(rnaseq.config);
  const data = $derived(rnaseq.importData);
  const samples = $derived(allSamples());
  const warnings = $derived(importWarnings());
  const importing = $derived(rnaseq.importPhase === "running");
  const groupNames = $derived(Object.keys(cfg.groups));
  const batchNames = $derived(Object.keys(cfg.batch));
  const pool = $derived(poolSamples());
  const regimeInfo = $derived(replicationRegimeOf(cfg));
  const showBatchUi = $derived(regimeInfo.showReplicateControls || batchNames.length > 0);
  const assignedCount = $derived(Object.values(cfg.groups).flat().length);
  const hasData = $derived(Boolean(data || cfg.data_file));
  const nonEmptyGroupCount = $derived(
    Object.values(cfg.groups).filter((list) => (list?.length ?? 0) > 0).length,
  );
  const canProceedToDesign = $derived(hasData && nonEmptyGroupCount >= 2);

  interface ActivePointerDrag {
    kind: "sample" | "group";
    samples: string[];
    group: string | null;
    startX: number;
    startY: number;
    x: number;
    y: number;
    active: boolean;
    label: string;
  }

  let sampleView = $state<"board" | "table">("board");
  let selectedRows = $state<string[]>([]);
  let lastClickedIdx = $state<number | null>(null);
  let sampleQuery = $state("");
  let statusFilter = $state<"all" | "unassigned" | "assigned">("all");
  let quickNewGroupName = $state("");
  let barNewGroupName = $state("");
  let addingBoardGroup = $state(false);
  let boardNewGroupVal = $state("");
  let ptrDrag = $state<ActivePointerDrag | null>(null);
  let dragOver = $state<string | "pool" | "__new__" | null>(null);
  let dragOverSample = $state<string | null>(null);
  let groupDropHint = $state<{ name: string; side: "before" | "after" } | null>(null);
  let editingGroup = $state<string | null>(null);
  let editingGroupVal = $state("");
  let editingBoardSample = $state<string | null>(null);
  let editingBoardSampleVal = $state("");
  let cleaningDirty = $state(false);
  let suppressNextClick = false;

  const dragKind = $derived(ptrDrag?.active ? ptrDrag.kind : null);
  const draggingGroup = $derived(ptrDrag?.active ? ptrDrag.group : null);

  // Live-preview Batch Rename Studio state
  let renameOpen = $state(false);
  let renameMode = $state<BatchRenameRule["mode"]>("replace");
  let renameFind = $state("");
  let renameReplace = $state("");
  let renameRegex = $state(false);
  let renameSep = $state("-");
  let renamePrefix = $state("");
  let renameSuffix = $state("");

  /** Action to auto-focus and select an inline edit input on mount. */
  function focusSelect(node: HTMLInputElement): void {
    queueMicrotask(() => {
      node.focus();
      node.select();
    });
  }

  /** Mounts the floating drag preview on document.body so fixed coords always match viewport. */
  function portalToBody(node: HTMLElement): { destroy(): void } {
    document.body.appendChild(node);
    return {
      destroy() {
        node.remove();
      },
    };
  }

  // Sample -> group / batch lookup maps
  const sampleGroupMap = $derived.by(() => {
    const out: Record<string, string> = {};
    for (const [g, list] of Object.entries(cfg.groups)) {
      for (const s of list) out[s] = g;
    }
    return out;
  });

  const sampleBatchMap = $derived.by(() => {
    const out: Record<string, string> = {};
    for (const [b, list] of Object.entries(cfg.batch)) {
      for (const s of list) out[s] = b;
    }
    return out;
  });

  // Filtered samples for both table & search-select workflows
  const visibleSamples = $derived.by(() => {
    const q = sampleQuery.trim().toLowerCase();
    return samples.filter((s) => {
      const grp = sampleGroupMap[s] ?? "";
      if (statusFilter === "unassigned" && grp) return false;
      if (statusFilter === "assigned" && !grp) return false;
      if (!q) return true;
      const lbl = (cfg.sample_labels[s] ?? "").toLowerCase();
      return (
        s.toLowerCase().includes(q) ||
        lbl.includes(q) ||
        grp.toLowerCase().includes(q)
      );
    });
  });

  const visiblePool = $derived.by(() => {
    const q = sampleQuery.trim().toLowerCase();
    if (!q) return pool;
    return pool.filter((s) => {
      const lbl = (cfg.sample_labels[s] ?? "").toLowerCase();
      return s.toLowerCase().includes(q) || lbl.includes(q);
    });
  });

  // Batch rename targets: selected samples if any, else currently visible samples
  const renameTargetSamples = $derived(
    selectedRows.length > 0 ? selectedRows : visibleSamples,
  );

  const renamePreview = $derived.by(() =>
    previewBatchRename(renameTargetSamples, cfg.sample_labels, cfg.groups, {
      mode: renameMode,
      find: renameFind,
      replace: renameReplace,
      useRegex: renameRegex,
      separator: renameSep,
      prefix: renamePrefix,
      suffix: renameSuffix,
    }),
  );

  const renameChangedItems = $derived(renamePreview.filter((item) => item.changed));

  const libStats = $derived.by(() => {
    if (!data?.librarySizes) return null;
    const vals = Object.values(data.librarySizes).filter(
      (v): v is number => typeof v === "number" && Number.isFinite(v) && v > 0,
    );
    if (vals.length === 0) return null;
    const min = Math.min(...vals);
    const max = Math.max(...vals);
    const ratio = min > 0 ? max / min : 0;
    return { min, max, ratio };
  });

  const idTypeBadge = $derived.by(() => {
    const g = data?.idTypeGuess || "unknown";
    if (g === "ensembl") return "Ensembl ID";
    if (g === "entrez") return "Entrez ID";
    if (g === "symbol") return "Gene Symbol";
    return "ID";
  });

  const selectedSet = $derived(new SvelteSet(selectedRows));
  const allVisibleSelected = $derived(
    visibleSamples.length > 0 && visibleSamples.every((s) => selectedSet.has(s)),
  );
  const labelInputEls: Record<string, HTMLInputElement | null> = {};

  function sampleDisplay(sample: string): string {
    return cfg.sample_labels[sample]?.trim() || sample;
  }

  function groupDotColor(name: string): string {
    const idx = groupNames.indexOf(name);
    if (idx < 0) return "transparent";
    return GROUP_COLORS[idx % GROUP_COLORS.length];
  }

  function detailOf(err: unknown): string {
    return err instanceof Error ? err.message : String(err);
  }

  function showImportError(err: unknown): void {
    rnaseq.importPhase = "error";
    rnaseq.importMessage = detailOf(err);
  }

  async function pickFile(): Promise<void> {
    try {
      const picked = await pickOpenFile({
        title: t("rnaseq.chooseFile"),
        filters: [{ name: t("rnaseq.countsFile"), extensions: ["csv", "tsv", "txt", "xlsx"] }],
      });
      if (!picked) return;
      await importCounts(picked);
      selectedRows = [];
      sampleQuery = "";
      statusFilter = "all";
      cleaningDirty = false;
    } catch (err) {
      showImportError(err);
    }
  }

  async function chooseFormat(id: (typeof MATRIX_FORMATS)[number]["id"]): Promise<void> {
    rnaseq.matrixFormat = id;
    if (rnaseq.importSourcePath) {
      try {
        await importCounts(rnaseq.importSourcePath, id);
        cleaningDirty = false;
      } catch (err) {
        showImportError(err);
      }
    }
  }

  async function reapplyCleaning(): Promise<void> {
    if (!rnaseq.importSourcePath) return;
    try {
      await importCounts(rnaseq.importSourcePath, rnaseq.matrixFormat);
      cleaningDirty = false;
      pushToast("success", t("rnaseq.cleaningReapplied"));
    } catch (err) {
      showImportError(err);
    }
  }

  function setSampleLabel(sample: string, value: string): void {
    updateConfig((draft) => {
      if (value && value.trim() !== sample) draft.sample_labels[sample] = value;
      else delete draft.sample_labels[sample];
    });
  }

  function setSampleGroup(sample: string, targetGroup: string): void {
    if (!targetGroup) {
      unassignSample(sample);
    } else if (targetGroup === "__new_self__") {
      createIndividualGroups([sample]);
    } else {
      assignSample(sample, targetGroup);
    }
  }

  function toggleSampleSelection(
    sample: string,
    index: number,
    shiftKey: boolean,
    list: readonly string[] = visibleSamples,
  ): void {
    if (suppressNextClick) return;
    if (shiftKey && lastClickedIdx !== null && list.length > 0) {
      const lo = Math.min(lastClickedIdx, index);
      const hi = Math.max(lastClickedIdx, index);
      const next = new SvelteSet(selectedRows);
      for (let i = lo; i <= hi; i += 1) {
        if (list[i]) next.add(list[i]);
      }
      selectedRows = [...next];
    } else if (selectedSet.has(sample)) {
      selectedRows = selectedRows.filter((s) => s !== sample);
    } else {
      selectedRows = [...selectedRows, sample];
    }
    lastClickedIdx = index;
  }

  function toggleAllVisible(): void {
    if (allVisibleSelected) {
      const vis = new SvelteSet(visibleSamples);
      selectedRows = selectedRows.filter((s) => !vis.has(s));
    } else {
      const next = new SvelteSet(selectedRows);
      for (const s of visibleSamples) next.add(s);
      selectedRows = [...next];
    }
  }

  function selectAllVisibleNow(): void {
    const next = new SvelteSet(selectedRows);
    for (const s of visibleSamples) next.add(s);
    selectedRows = [...next];
  }

  function quickAssignSelectedToGroup(targetGroup: string): void {
    if (selectedRows.length === 0) return;
    batchAssignSamples(selectedRows, targetGroup);
    pushToast(
      "success",
      t("rnaseq.assignedToGroupToast", { count: selectedRows.length, group: targetGroup }),
    );
    selectedRows = [];
  }

  function quickCreateGroupFromSelection(): void {
    const name = quickNewGroupName.trim();
    if (!name || selectedRows.length === 0) return;
    const created = createGroupWithSamples(name, selectedRows);
    if (created) {
      pushToast(
        "success",
        t("rnaseq.assignedToGroupToast", { count: selectedRows.length, group: created }),
      );
      quickNewGroupName = "";
      selectedRows = [];
    }
  }

  function quickCreateEmptyGroup(): void {
    const name = barNewGroupName.trim();
    if (!name) return;
    if (name in cfg.groups) {
      pushToast("error", t("rnaseq.errGroupExists"));
      return;
    }
    createGroupWithSamples(name, []);
    barNewGroupName = "";
  }

  function quickMakeIndividualGroups(): void {
    if (selectedRows.length === 0) return;
    const count = createIndividualGroups(selectedRows);
    pushToast("success", t("rnaseq.eachOwnGroupToast", { count }));
    selectedRows = [];
  }

  function quickUnassignSelected(): void {
    if (selectedRows.length === 0) return;
    batchUnassignSamples(selectedRows);
    selectedRows = [];
  }

  function quickAssignSelectedToBatch(batchName: string): void {
    if (selectedRows.length === 0) return;
    batchAssignBatch(selectedRows, batchName);
    selectedRows = [];
  }

  function applyBatchRenameNow(): void {
    if (renameChangedItems.length === 0) return;
    const updates: Record<string, string> = {};
    for (const item of renameChangedItems) {
      updates[item.sample] = item.after;
    }
    applySampleLabels(updates);
    pushToast("success", t("rnaseq.batchRenameApplied", { count: renameChangedItems.length }));
  }

  function resetLabelsNow(): void {
    clearSampleLabels(selectedRows.length > 0 ? selectedRows : undefined);
    pushToast("info", t("rnaseq.labelsResetToast"));
  }

  function handleLabelKeydown(event: KeyboardEvent, idx: number): void {
    if (event.key === "Enter" || event.key === "ArrowDown") {
      event.preventDefault();
      const nextSample = visibleSamples[idx + 1];
      if (nextSample) {
        const el = labelInputEls[nextSample];
        el?.focus();
        el?.select();
      }
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      const prevSample = visibleSamples[idx - 1];
      if (prevSample) {
        const el = labelInputEls[prevSample];
        el?.focus();
        el?.select();
      }
    }
  }

  function handleLabelPaste(event: ClipboardEvent, startIdx: number): void {
    const text = event.clipboardData?.getData("text/plain") ?? "";
    if (!text.includes("\n") && !text.includes("\r")) return;
    const lines = parsePastedColumn(text);
    if (lines.length <= 1) return;
    event.preventDefault();
    const updates: Record<string, string> = {};
    let filled = 0;
    for (let i = 0; i < lines.length; i += 1) {
      const targetSample = visibleSamples[startIdx + i];
      if (!targetSample) break;
      updates[targetSample] = lines[i];
      filled += 1;
    }
    applySampleLabels(updates);
    if (filled > 0) {
      pushToast("success", t("rnaseq.pastedLabelsToast", { count: filled }));
    }
  }

  function runSmartAutoGroup(): void {
    if (samples.length === 0) return;
    const inferred = inferGroupsFromSamples(samples);
    const gCount = Object.keys(inferred).length;
    if (gCount === 0) return;
    applyAutoGroups(inferred);
    selectedRows = [];
    pushToast("success", t("rnaseq.autoGrouped", { groups: gCount, samples: samples.length }));
  }

  function startRenameGroup(name: string): void {
    editingGroup = name;
    editingGroupVal = name;
  }

  function commitRenameGroup(): void {
    if (editingGroup && editingGroupVal.trim() && editingGroupVal.trim() !== editingGroup) {
      renameGroup(editingGroup, editingGroupVal.trim());
    }
    editingGroup = null;
  }

  function startEditBoardSample(sample: string): void {
    editingBoardSample = sample;
    editingBoardSampleVal = cfg.sample_labels[sample] ?? sample;
  }

  function commitEditBoardSample(): void {
    if (editingBoardSample) {
      setSampleLabel(editingBoardSample, editingBoardSampleVal);
    }
    editingBoardSample = null;
  }

  async function deleteGroupWithConfirm(name: string): Promise<void> {
    const related = comparisonsUsingGroup(name);
    const message =
      related > 0
        ? t("rnaseq.deleteGroupConfirmRelated", { name, count: related })
        : t("rnaseq.deleteGroupConfirm", { name });
    const ok = await confirmDialog({
      title: t("rnaseq.deleteGroupTitle"),
      message,
      kind: "warning",
    });
    if (!ok) return;
    removeGroup(name);
  }

  function detachPointerListeners(): void {
    window.removeEventListener("pointermove", handleWindowPointerMove);
    window.removeEventListener("pointerup", handleWindowPointerUp);
    window.removeEventListener("pointercancel", handleWindowPointerCancel);
    window.removeEventListener("keydown", handleWindowDragKeydown);
    document.body.style.userSelect = "";
  }

  function clearDragState(): void {
    detachPointerListeners();
    ptrDrag = null;
    dragOver = null;
    dragOverSample = null;
    groupDropHint = null;
  }

  onDestroy(() => {
    detachPointerListeners();
  });

  function isInteractiveTarget(target: EventTarget | null): boolean {
    if (!(target instanceof HTMLElement)) return false;
    return Boolean(target.closest("input, select, textarea, [data-no-drag]"));
  }

  function startSamplePointerDrag(event: PointerEvent, sample: string): void {
    if (event.button !== 0 || event.detail >= 2 || editingBoardSample === sample) return;
    if (isInteractiveTarget(event.target)) return;
    event.stopPropagation();
    const payload = selectedSet.has(sample) ? [...selectedRows] : [sample];
    ptrDrag = {
      kind: "sample",
      samples: payload,
      group: null,
      startX: event.clientX,
      startY: event.clientY,
      x: event.clientX,
      y: event.clientY,
      active: false,
      label: sampleDisplay(sample),
    };
    window.addEventListener("pointermove", handleWindowPointerMove);
    window.addEventListener("pointerup", handleWindowPointerUp);
    window.addEventListener("pointercancel", handleWindowPointerCancel);
    window.addEventListener("keydown", handleWindowDragKeydown);
  }

  function startGroupPointerDrag(event: PointerEvent, name: string): void {
    if (event.button !== 0 || event.detail >= 2 || editingGroup === name || editingBoardSample !== null) return;
    if (isInteractiveTarget(event.target)) return;
    ptrDrag = {
      kind: "group",
      samples: [],
      group: name,
      startX: event.clientX,
      startY: event.clientY,
      x: event.clientX,
      y: event.clientY,
      active: false,
      label: name,
    };
    window.addEventListener("pointermove", handleWindowPointerMove);
    window.addEventListener("pointerup", handleWindowPointerUp);
    window.addEventListener("pointercancel", handleWindowPointerCancel);
    window.addEventListener("keydown", handleWindowDragKeydown);
  }

  function updateDropTargetAtPoint(clientX: number, clientY: number): void {
    if (!ptrDrag) return;
    const el = document.elementFromPoint(clientX, clientY);
    if (!(el instanceof HTMLElement)) {
      dragOver = null;
      dragOverSample = null;
      groupDropHint = null;
      return;
    }

    if (ptrDrag.kind === "group") {
      dragOver = null;
      dragOverSample = null;
      const groupEl = el.closest<HTMLElement>("[data-drop-group]");
      const targetName = groupEl?.dataset.dropGroup;
      if (groupEl && targetName && targetName !== ptrDrag.group) {
        const rect = groupEl.getBoundingClientRect();
        const side: "before" | "after" = clientX < rect.left + rect.width / 2 ? "before" : "after";
        groupDropHint = { name: targetName, side };
      } else {
        groupDropHint = null;
      }
      return;
    }

    // Sample drag hit-test (most specific first)
    groupDropHint = null;
    const sampleEl = el.closest<HTMLElement>("[data-drop-sample]");
    if (sampleEl) {
      const targetSample = sampleEl.dataset.dropSample ?? null;
      const targetGroup = sampleEl.dataset.dropSampleGroup ?? null;
      if (targetSample && targetGroup) {
        dragOver = targetGroup;
        dragOverSample = targetSample;
        return;
      }
    }

    dragOverSample = null;
    if (el.closest("[data-drop-new-group]")) {
      dragOver = "__new__";
      return;
    }
    const groupEl = el.closest<HTMLElement>("[data-drop-group]");
    if (groupEl?.dataset.dropGroup) {
      dragOver = groupEl.dataset.dropGroup;
      return;
    }
    if (el.closest("[data-drop-pool]")) {
      dragOver = "pool";
      return;
    }
    dragOver = null;
  }

  function handleWindowPointerMove(event: PointerEvent): void {
    if (!ptrDrag) return;
    if (!ptrDrag.active) {
      if (Math.hypot(event.clientX - ptrDrag.startX, event.clientY - ptrDrag.startY) < 5) {
        return;
      }
      ptrDrag.active = true;
      document.body.style.userSelect = "none";
      window.getSelection()?.removeAllRanges();
    }
    ptrDrag.x = event.clientX;
    ptrDrag.y = event.clientY;
    updateDropTargetAtPoint(event.clientX, event.clientY);
  }

  function handleWindowPointerUp(event: PointerEvent): void {
    const current = ptrDrag;
    if (!current) {
      clearDragState();
      return;
    }

    if (current.active) {
      updateDropTargetAtPoint(event.clientX, event.clientY);
      suppressNextClick = true;
      setTimeout(() => {
        suppressNextClick = false;
      }, 0);

      if (current.kind === "group" && current.group && groupDropHint) {
        if (current.group !== groupDropHint.name) {
          reorderGroup(current.group, groupDropHint.name, groupDropHint.side);
        }
      } else if (current.kind === "sample" && current.samples.length > 0) {
        const list = current.samples;
        if (dragOver === "__new__") {
          if (list.length === 1) {
            createIndividualGroups(list);
            selectedRows = selectedRows.filter((s) => s !== list[0]);
          } else {
            let idx = Object.keys(cfg.groups).length + 1;
            while (cfg.groups[`Group${idx}`]) idx += 1;
            const created = createGroupWithSamples(`Group${idx}`, list);
            selectedRows = selectedRows.filter((s) => !list.includes(s));
            if (created) startRenameGroup(created);
          }
        } else if (dragOver === "pool") {
          batchUnassignSamples(list);
          selectedRows = selectedRows.filter((s) => !list.includes(s));
        } else if (dragOver) {
          if (dragOverSample && list.length === 1 && list[0] !== dragOverSample) {
            reorderSampleInGroup(dragOver, list[0], dragOverSample);
            selectedRows = selectedRows.filter((s) => s !== list[0]);
          } else {
            batchAssignSamples(list, dragOver);
            selectedRows = selectedRows.filter((s) => !list.includes(s));
          }
        }
      }
    }

    clearDragState();
  }

  function handleWindowPointerCancel(): void {
    clearDragState();
  }

  function handleWindowDragKeydown(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      clearDragState();
    }
  }

  function commitBoardNewGroup(): void {
    const name = boardNewGroupVal.trim();
    if (name) {
      if (name in cfg.groups) {
        pushToast("error", t("rnaseq.errGroupExists"));
      } else {
        createGroupWithSamples(name, []);
      }
    }
    boardNewGroupVal = "";
    addingBoardGroup = false;
  }

  function proceedToDesign(): void {
    if (!hasData) {
      pushToast("warning", t("rnaseq.nextHintNeedImport"));
      return;
    }
    if (nonEmptyGroupCount < 2) {
      pushToast("warning", t("rnaseq.nextHintNeedGroups", { count: nonEmptyGroupCount }));
      return;
    }
    goStep("design");
  }
</script>

<div class="flex flex-col gap-3">
  <!-- ── 1. Matrix Import & Pre-flight QC Card ────────────────────────── -->
  <section class="mynx-card flex flex-col">
    <div class="flex flex-wrap items-center gap-2 border-b border-separator px-3 py-2">
      <IconFileImport size={15} stroke={1.75} class="text-accent" aria-hidden="true" />
      <span class="text-callout font-semibold">{t("rnaseq.countsFile")}</span>
      <InfoTip text={t("rnaseq.tipMatrixFormat")} />
      <div class="ml-auto flex flex-wrap items-center gap-1.5">
        <div
          class="inline-flex rounded-lg border border-border bg-surface-2 p-0.5"
          role="radiogroup"
          aria-label={t("rnaseq.countsFile")}
        >
          {#each MATRIX_FORMATS as fmt (fmt.id)}
            <button
              type="button"
              role="radio"
              aria-checked={rnaseq.matrixFormat === fmt.id}
              title={t(fmt.subKey)}
              class="rounded-md px-2 py-0.5 text-footnote transition-colors {rnaseq.matrixFormat ===
              fmt.id
                ? 'bg-selected font-semibold text-text'
                : 'text-text-secondary hover:text-text'}"
              onclick={() => void chooseFormat(fmt.id)}
            >
              {t(fmt.labelKey)}
            </button>
          {/each}
        </div>
        {#if data}
          <button type="button" class="mynx-btn" onclick={() => void pickFile()}>
            {t("rnaseq.replaceFile")}
          </button>
        {/if}
      </div>
    </div>

    <div class="flex flex-col gap-3 p-3">
      {#if !data}
        <div
          class="flex min-h-[140px] w-full flex-col items-center justify-center gap-1.5 rounded-xl border border-dashed p-5 text-center transition-colors {rnaseq.dragOver
            ? 'border-accent bg-accent/10'
            : 'border-border bg-surface-2/40 hover:border-accent/60'}"
        >
          <IconTable size={28} stroke={1.5} class="text-accent" aria-hidden="true" />
          <span class="text-subheadline font-medium">{t("rnaseq.dropCounts")}</span>
          <span class="text-footnote text-text-secondary">{t("rnaseq.dropCountsHint")}</span>
          <span class="text-footnote text-text-secondary">{t("rnaseq.rawCountsHint")}</span>
          <button type="button" class="mynx-btn mynx-btn-primary mt-2"
            disabled={rnaseq.importPhase === "running"} onclick={() => void pickFile()}>
            <IconFileImport size={15} stroke={1.75} aria-hidden="true" />
            {t("rnaseq.countsFile")}
          </button>
        </div>
      {:else}
        <!-- Compact file identity + Pre-flight QC metrics -->
        <div class="flex flex-wrap items-center gap-3">
          <div class="flex min-w-0 flex-1 items-center gap-2.5">
            <span
              class="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-accent/12 text-accent"
            >
              <IconTable size={18} stroke={1.75} aria-hidden="true" />
            </span>
            <div class="min-w-0 flex-1">
              <div class="flex items-center gap-2">
                <span
                  class="mynx-truncate text-callout font-semibold"
                  title={rnaseq.importSourcePath}
                >
                  {baseName(rnaseq.importSourcePath)}
                </span>
                <span class="mynx-badge mynx-badge-queued">{appliedFormatLabel()}</span>
                <span class="mynx-badge mynx-badge-queued">{idTypeBadge}</span>
                {#if data.converted}
                  <span class="mynx-badge mynx-badge-success" title={cfg.data_file}>
                    {t("rnaseq.normalizedCache")}
                  </span>
                {/if}
              </div>
              <CopyableText text={rnaseq.importSourcePath} />
            </div>
          </div>

          <!-- Pre-flight QC strip -->
          <div class="flex flex-wrap items-center gap-2">
            <div class="rounded-lg bg-surface-2 px-2.5 py-1.5">
              <div class="text-caption2 text-text-secondary">{t("rnaseq.genesRow")}</div>
              <div class="mynx-num text-callout font-semibold">
                {data.totalGenes.toLocaleString()}
              </div>
            </div>
            <div class="rounded-lg bg-surface-2 px-2.5 py-1.5">
              <div class="text-caption2 text-text-secondary">{t("rnaseq.samplesCol")}</div>
              <div class="mynx-num text-callout font-semibold">{samples.length}</div>
            </div>
            {#if libStats}
              <div class="rounded-lg bg-surface-2 px-2.5 py-1.5">
                <div class="text-caption2 text-text-secondary">{t("rnaseq.qcLibDepth")}</div>
                <div class="mynx-num text-callout font-semibold">
                  {formatReadCount(libStats.min)} – {formatReadCount(libStats.max)}
                </div>
              </div>
            {/if}
            <div class="rounded-lg bg-surface-2 px-2.5 py-1.5">
              <div class="text-caption2 text-text-secondary">{t("rnaseq.qcIntegerRatio")}</div>
              <div
                class="mynx-num text-callout font-semibold {data.integerRatio < 0.7
                  ? 'text-danger'
                  : data.integerRatio < 0.99
                    ? 'text-warning'
                    : 'text-success'}"
              >
                {Math.round(data.integerRatio * 100)}%
              </div>
            </div>
          </div>
        </div>

        <!-- Collapsible Matrix Cleaning Options -->
        <details class="border-t border-separator pt-2">
          <summary
            class="flex cursor-pointer items-center gap-1.5 text-footnote font-medium text-text-secondary hover:text-text"
          >
            <IconSliders size={13} stroke={1.75} aria-hidden="true" />
            <span>{t("rnaseq.matrixCleaningOptions")}</span>
            {#if cleaningDirty}
              <span class="mynx-badge mynx-badge-running ml-1">{t("rnaseq.cleaningPending")}</span>
            {/if}
          </summary>
          <div class="mt-2.5 grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
            <label class="flex min-w-0 flex-col gap-1">
              <span class="flex items-center gap-1 text-footnote text-text-secondary">
                <span>{t("rnaseq.geneColLabel")}</span>
                <InfoTip text={t("rnaseq.tipGeneCol")} />
              </span>
              <select
                class="mynx-input"
                value={String(cfg.input.gene_col)}
                onchange={(e) => {
                  cfg.input.gene_col = Number(e.currentTarget.value) || 1;
                  cleaningDirty = true;
                }}
              >
                {#if data.allColumns.length > 0}
                  {#each data.allColumns as colName, idx (idx)}
                    <option value={String(idx + 1)}>#{idx + 1} · {colName || `col${idx + 1}`}</option>
                  {/each}
                {:else}
                  <option value="1">#1 · {data.geneCol}</option>
                {/if}
              </select>
            </label>
            <label class="flex min-w-0 flex-col gap-1">
              <span class="flex items-center gap-1 text-footnote text-text-secondary">
                <span>{t("rnaseq.duplicateGenesLabel")}</span>
                <InfoTip text={t("rnaseq.tipDuplicateGenes")} />
              </span>
              <select
                class="mynx-input"
                value={cfg.input.duplicate_genes}
                onchange={(e) => {
                  cfg.input.duplicate_genes = e.currentTarget.value as DuplicateGenes;
                  cleaningDirty = true;
                }}
              >
                <option value="sum">{t("rnaseq.dupSum")}</option>
                <option value="max_mean">{t("rnaseq.dupMaxMean")}</option>
                <option value="make_unique">{t("rnaseq.dupMakeUnique")}</option>
              </select>
            </label>
            <label class="flex min-w-0 flex-col gap-1">
              <span class="flex items-center gap-1 text-footnote text-text-secondary">
                <span>{t("rnaseq.roundingLabel")}</span>
                <InfoTip text={t("rnaseq.tipRounding")} />
              </span>
              <select
                class="mynx-input"
                value={cfg.input.rounding}
                onchange={(e) => {
                  cfg.input.rounding = e.currentTarget.value as CountRounding;
                  cleaningDirty = true;
                }}
              >
                <option value="round">{t("rnaseq.roundHalfUp")}</option>
                <option value="floor">{t("rnaseq.roundFloor")}</option>
                <option value="ceiling">{t("rnaseq.roundCeiling")}</option>
              </select>
            </label>
            <div class="flex items-end justify-between gap-2">
              <div class="flex items-center gap-1.5">
                <Switch
                  checked={cfg.input.drop_empty_gene}
                  label={t("rnaseq.dropEmptyGene")}
                  onchange={(next) => {
                    cfg.input.drop_empty_gene = next;
                    cleaningDirty = true;
                  }}
                />
                <span class="text-footnote text-text-secondary">{t("rnaseq.dropEmptyGene")}</span>
                <InfoTip text={t("rnaseq.tipDropEmptyGene")} />
              </div>
              <button
                type="button"
                class="mynx-btn {cleaningDirty ? 'mynx-btn-primary' : ''}"
                disabled={importing}
                onclick={() => void reapplyCleaning()}
              >
                <IconRefresh size={13} stroke={1.75} aria-hidden="true" />
                {t("rnaseq.reapplyCleaning")}
              </button>
            </div>
          </div>
        </details>

        {#if warnings.length > 0}
          <div class="flex flex-col gap-1" role="alert">
            {#each warnings as warning, i (i)}
              <p class="mynx-callout mynx-callout-warning rounded-lg bg-warning/10 px-3 py-2 text-callout text-warning">
                {warning}
              </p>
            {/each}
          </div>
        {/if}
      {/if}

      {#if rnaseq.importPhase === "error" && rnaseq.importMessage}
        <p class="rounded-lg bg-danger/10 px-3 py-2 text-callout text-danger" role="alert">
          {rnaseq.importMessage}
        </p>
      {/if}
      {#if importing}
        <p class="text-callout text-text-secondary" role="status">{t("rnaseq.importing")}</p>
      {/if}
    </div>
  </section>

  <!-- ── 2. Unified Sample Selection, Renaming & Grouping Workbench ───── -->
  {#if samples.length > 0}
    <section class="mynx-card flex flex-col">
      <!-- Header toolbar -->
      <div class="flex flex-wrap items-center gap-2 border-b border-separator px-3 py-2">
        <IconLayersIntersect size={15} stroke={1.75} class="text-accent" aria-hidden="true" />
        <span class="text-callout font-semibold">{t("rnaseq.sampleSheetTitle")}</span>
        <span class="mynx-badge mynx-badge-queued mynx-num">
          {assignedCount}/{samples.length}
        </span>
        {#if regimeInfo.regime !== "none"}
          <span
            class="mynx-badge {regimeInfo.regime === 'all_replicate'
              ? 'mynx-badge-success'
              : regimeInfo.regime === 'all_noreplicate'
                ? 'mynx-badge-queued'
                : 'mynx-badge-running'}"
          >
            {regimeInfo.regime === "all_replicate"
              ? t("rnaseq.regimeAllReplicateShort")
              : regimeInfo.regime === "all_noreplicate"
                ? t("rnaseq.regimeAllNoReplicateShort")
                : t("rnaseq.regimeMixedShort")}
          </span>
        {/if}

        <div class="ml-auto flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            class="mynx-btn"
            title={t("rnaseq.autoGroupHint")}
            onclick={runSmartAutoGroup}
          >
            <IconSparkles size={13} stroke={1.75} aria-hidden="true" />
            {t("rnaseq.autoGroupBtn")}
          </button>
          <button
            type="button"
            class="mynx-btn {renameOpen ? 'mynx-btn-primary' : ''}"
            onclick={() => (renameOpen = !renameOpen)}
          >
            <IconPencil size={13} stroke={1.75} aria-hidden="true" />
            {t("rnaseq.batchRenameBtn")}
          </button>
          <button
            type="button"
            class="mynx-btn"
            onclick={() => void importSampleSheetFromDialog()}
          >
            <IconUpload size={13} stroke={1.75} aria-hidden="true" />
            {t("rnaseq.importSampleSheet")}
          </button>
          <button
            type="button"
            class="mynx-btn"
            onclick={() => void exportSampleSheetToDialog()}
          >
            <IconDownload size={13} stroke={1.75} aria-hidden="true" />
            {t("rnaseq.exportSampleSheet")}
          </button>
          <div class="inline-flex rounded-lg border border-border bg-surface-2 p-0.5">
            <button
              type="button"
              class="inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-footnote transition-colors {sampleView ===
              'board'
                ? 'bg-selected font-semibold text-text'
                : 'text-text-secondary hover:text-text'}"
              onclick={() => (sampleView = "board")}
            >
              <IconLayoutKanban size={12} stroke={1.75} aria-hidden="true" />
              {t("rnaseq.viewBoard")}
            </button>
            <button
              type="button"
              class="inline-flex items-center gap-1 rounded-md px-2 py-0.5 text-footnote transition-colors {sampleView ===
              'table'
                ? 'bg-selected font-semibold text-text'
                : 'text-text-secondary hover:text-text'}"
              onclick={() => (sampleView = "table")}
            >
              <IconTable size={12} stroke={1.75} aria-hidden="true" />
              {t("rnaseq.viewTable")}
            </button>
          </div>
        </div>
      </div>

      <!-- Compact contextual bar (clean in Board view, full Group-Order strip in Table view) -->
      <div class="flex flex-col gap-2 border-b border-separator bg-surface-2/35 px-3 py-2">
        {#if sampleView === "table" || showBatchUi}
          <div class="flex flex-wrap items-center gap-1.5">
            {#if sampleView === "table"}
              <span class="text-footnote font-medium text-text-secondary">
                {t("rnaseq.groupOrderLabel")}:
              </span>
              {#each groupNames as name, idx (name)}
                {@const count = cfg.groups[name]?.length ?? 0}
                <div
                  data-drop-group={name}
                  onpointerdown={(e) => startGroupPointerDrag(e, name)}
                  role="listitem"
                  class="inline-flex cursor-grab select-none items-center gap-1 rounded-full border bg-surface px-2 py-0.5 text-footnote transition-colors {groupDropHint?.name ===
                  name
                    ? 'border-accent bg-accent/10'
                    : 'border-border'}"
                >
                  <IconGripVertical
                    size={11}
                    stroke={1.75}
                    class="text-text-tertiary"
                    aria-hidden="true"
                  />
                  <span
                    class="h-2 w-2 shrink-0 rounded-full"
                    style={`background-color: ${groupDotColor(name)}`}
                    aria-hidden="true"
                  ></span>
                  {#if editingGroup === name}
                    <input
                      type="text"
                      class="mynx-input h-5 w-28 px-1.5 text-footnote"
                      bind:value={editingGroupVal}
                      use:focusSelect
                      onblur={commitRenameGroup}
                      onkeydown={(e) => {
                        if (e.key === "Enter") commitRenameGroup();
                        if (e.key === "Escape") editingGroup = null;
                      }}
                    />
                  {:else}
                    <button
                      type="button"
                      class="font-medium hover:text-accent"
                      title={t("rnaseq.clickRenameGroup")}
                      ondblclick={() => startRenameGroup(name)}
                      onclick={() => startRenameGroup(name)}
                    >
                      {name}
                    </button>
                  {/if}
                  <span class="mynx-num text-caption2 text-text-secondary">({count})</span>
                  <button
                    type="button"
                    data-no-drag
                    class="text-text-secondary hover:text-text disabled:opacity-30"
                    aria-label={t("rnaseq.moveGroupLeft")}
                    disabled={idx === 0}
                    onclick={() => moveGroupOrder(name, -1)}
                  >
                    <IconArrowLeft size={11} stroke={1.75} aria-hidden="true" />
                  </button>
                  <button
                    type="button"
                    data-no-drag
                    class="text-text-secondary hover:text-text disabled:opacity-30"
                    aria-label={t("rnaseq.moveGroupRight")}
                    disabled={idx === groupNames.length - 1}
                    onclick={() => moveGroupOrder(name, 1)}
                  >
                    <IconArrowRight size={11} stroke={1.75} aria-hidden="true" />
                  </button>
                  <button
                    type="button"
                    data-no-drag
                    class="text-text-secondary hover:text-danger"
                    aria-label={t("rnaseq.deleteGroup")}
                    onclick={() => void deleteGroupWithConfirm(name)}
                  >
                    <IconX size={11} stroke={2} aria-hidden="true" />
                  </button>
                </div>
              {/each}

              <!-- Direct named group creation (type + Enter) -->
              <div class="inline-flex items-center gap-1">
                <input
                  type="text"
                  class="mynx-input h-6 w-32 px-2 text-footnote"
                  bind:value={barNewGroupName}
                  placeholder={t("rnaseq.newGroupPlaceholder")}
                  aria-label={t("rnaseq.newGroupPlaceholder")}
                  onkeydown={(e) => {
                    if (e.key === "Enter") quickCreateEmptyGroup();
                  }}
                />
                <button
                  type="button"
                  class="mynx-btn h-6 px-2 text-footnote"
                  disabled={!barNewGroupName.trim()}
                  onclick={quickCreateEmptyGroup}
                >
                  <IconPlus size={12} stroke={1.75} aria-hidden="true" />
                  {t("rnaseq.addGroup")}
                </button>
              </div>
            {/if}

            {#if showBatchUi}
              {#if sampleView === "table"}
                <span class="mx-1 h-4 w-px bg-separator" aria-hidden="true"></span>
              {/if}
              <span class="text-footnote font-medium text-text-secondary">{t("rnaseq.batch")}:</span>
              {#each batchNames as bname (bname)}
                <div class="inline-flex items-center gap-1 rounded-full border border-border bg-surface px-2 py-0.5 text-footnote">
                  <input
                    type="text"
                    class="w-16 bg-transparent text-footnote font-medium outline-none focus:text-accent"
                    value={bname}
                    aria-label={t("rnaseq.batchNameAria")}
                    onchange={(e) => renameBatch(bname, e.currentTarget.value)}
                  />
                  <span class="mynx-num text-caption2 text-text-secondary">
                    ({cfg.batch[bname]?.length ?? 0})
                  </span>
                  <button
                    type="button"
                    class="text-text-secondary hover:text-danger"
                    aria-label={t("rnaseq.deleteBatch")}
                    onclick={() => removeBatch(bname)}
                  >
                    <IconX size={11} stroke={2} aria-hidden="true" />
                  </button>
                </div>
              {/each}
              <button type="button" class="mynx-btn h-6 px-2 text-footnote" onclick={() => addBatch()}>
                <IconPlus size={12} stroke={1.75} aria-hidden="true" />
                {t("rnaseq.addBatch")}
              </button>
            {/if}
          </div>
        {/if}

        <!-- Search + status filter + 1-click select-visible bar -->
        <div class="flex flex-wrap items-center gap-2">
          <div class="relative flex min-w-[200px] max-w-xs flex-1 items-center">
            <IconSearch
              size={13}
              stroke={1.75}
              class="pointer-events-none absolute left-2.5 text-text-secondary"
              aria-hidden="true"
            />
            <input
              type="text"
              class="mynx-input h-7 w-full pl-7 pr-7 text-footnote"
              bind:value={sampleQuery}
              placeholder={t("rnaseq.searchSamplesPlaceholder")}
              aria-label={t("rnaseq.searchSamplesPlaceholder")}
            />
            {#if sampleQuery}
              <button
                type="button"
                class="absolute right-2 text-text-secondary hover:text-text"
                aria-label={t("common.clear")}
                onclick={() => (sampleQuery = "")}
              >
                <IconX size={12} stroke={2} aria-hidden="true" />
              </button>
            {/if}
          </div>

          {#if sampleView === "table"}
            <div class="inline-flex rounded-lg border border-border bg-surface p-0.5 text-footnote">
              <button
                type="button"
                class="rounded-md px-2 py-0.5 transition-colors {statusFilter === 'all'
                  ? 'bg-accent font-medium text-on-accent'
                  : 'text-text-secondary hover:text-text'}"
                onclick={() => (statusFilter = "all")}
              >
                {t("rnaseq.filterAll")} ({samples.length})
              </button>
              <button
                type="button"
                class="rounded-md px-2 py-0.5 transition-colors {statusFilter === 'unassigned'
                  ? 'bg-accent font-medium text-on-accent'
                  : 'text-text-secondary hover:text-text'}"
                onclick={() => (statusFilter = "unassigned")}
              >
                {t("rnaseq.unassigned")} ({pool.length})
              </button>
              <button
                type="button"
                class="rounded-md px-2 py-0.5 transition-colors {statusFilter === 'assigned'
                  ? 'bg-accent font-medium text-on-accent'
                  : 'text-text-secondary hover:text-text'}"
                onclick={() => (statusFilter = "assigned")}
              >
                {t("rnaseq.filterAssigned")} ({assignedCount})
              </button>
            </div>
          {/if}

          {#if (sampleQuery.trim() || (sampleView === "table" && statusFilter !== "all")) && visibleSamples.length > 0}
            <button
              type="button"
              class="mynx-btn h-7 px-2.5 text-footnote"
              onclick={selectAllVisibleNow}
            >
              <IconCheck size={12} stroke={1.75} aria-hidden="true" />
              {t("rnaseq.selectFilteredCount", { count: visibleSamples.length })}
            </button>
          {/if}
        </div>

        <!-- Live-preview Batch Rename Studio (collapsible) -->
        {#if renameOpen}
          <div class="flex flex-col gap-2.5 rounded-lg border border-accent/35 bg-surface p-2.5">
            <div class="flex flex-wrap items-center gap-2">
              <IconPencil size={13} stroke={1.75} class="text-accent" aria-hidden="true" />
              <span class="text-footnote font-semibold">{t("rnaseq.batchRenameTitle")}</span>
              <span class="mynx-badge mynx-badge-queued">
                {selectedRows.length > 0
                  ? t("rnaseq.renameScopeSelected", { count: selectedRows.length })
                  : t("rnaseq.renameScopeVisible", { count: visibleSamples.length })}
              </span>

              <div class="ml-auto inline-flex rounded-lg border border-border bg-surface-2 p-0.5 text-footnote">
                {#each ["replace", "by_group", "affix"] as m (m)}
                  <button
                    type="button"
                    class="rounded-md px-2 py-0.5 transition-colors {renameMode === m
                      ? 'bg-accent font-medium text-on-accent'
                      : 'text-text-secondary hover:text-text'}"
                    onclick={() => (renameMode = m as BatchRenameRule["mode"])}
                  >
                    {m === "replace"
                      ? t("rnaseq.renameModeReplace")
                      : m === "by_group"
                        ? t("rnaseq.renameModeByGroup")
                        : t("rnaseq.renameModeAffix")}
                  </button>
                {/each}
              </div>
            </div>

            {#if renameMode === "replace"}
              <div class="flex flex-wrap items-center gap-2">
                <input
                  type="text"
                  class="mynx-input h-7 min-w-[140px] flex-1 text-footnote"
                  bind:value={renameFind}
                  placeholder={t("rnaseq.renameFindPlaceholder")}
                  aria-label={t("rnaseq.renameFindPlaceholder")}
                />
                <span class="text-footnote text-text-secondary">→</span>
                <input
                  type="text"
                  class="mynx-input h-7 min-w-[140px] flex-1 text-footnote"
                  bind:value={renameReplace}
                  placeholder={t("rnaseq.renameReplacePlaceholder")}
                  aria-label={t("rnaseq.renameReplacePlaceholder")}
                />
                <label class="inline-flex items-center gap-1.5 text-footnote text-text-secondary">
                  <input type="checkbox" bind:checked={renameRegex} />
                  <span>Regex</span>
                </label>
                <div class="flex flex-wrap items-center gap-1">
                  <button
                    type="button"
                    class="mynx-chip text-caption2"
                    onclick={() => {
                      renameRegex = false;
                      renameFind = "_";
                      renameReplace = " ";
                    }}
                  >
                    {t("rnaseq.renamePresetUnderscoreSpace")}
                  </button>
                  <button
                    type="button"
                    class="mynx-chip text-caption2"
                    onclick={() => {
                      renameRegex = true;
                      renameFind = "[._-](counts|count|bam|sorted)$";
                      renameReplace = "";
                    }}
                  >
                    {t("rnaseq.renamePresetStripSuffix")}
                  </button>
                </div>
              </div>
            {:else if renameMode === "by_group"}
              <div class="flex flex-wrap items-center gap-2 text-footnote">
                <span class="text-text-secondary">{t("rnaseq.renameSepLabel")}:</span>
                <select
                  class="mynx-input h-7 text-footnote"
                  bind:value={renameSep}
                  aria-label={t("rnaseq.renameSepLabel")}
                >
                  <option value="-">Group-1</option>
                  <option value="_">Group_1</option>
                  <option value=" ">Group 1</option>
                  <option value=" #">Group #1</option>
                </select>
                <span class="text-caption2 text-text-secondary">
                  {t("rnaseq.renameByGroupHint")}
                </span>
              </div>
            {:else}
              <div class="flex flex-wrap items-center gap-2">
                <input
                  type="text"
                  class="mynx-input h-7 min-w-[140px] flex-1 text-footnote"
                  bind:value={renamePrefix}
                  placeholder={t("rnaseq.renamePrefixPlaceholder")}
                  aria-label={t("rnaseq.renamePrefixPlaceholder")}
                />
                <input
                  type="text"
                  class="mynx-input h-7 min-w-[140px] flex-1 text-footnote"
                  bind:value={renameSuffix}
                  placeholder={t("rnaseq.renameSuffixPlaceholder")}
                  aria-label={t("rnaseq.renameSuffixPlaceholder")}
                />
              </div>
            {/if}

            <!-- Real-time diff preview + apply/reset -->
            <div class="flex flex-wrap items-center gap-2 border-t border-separator pt-2">
              <div class="flex min-w-0 flex-1 flex-wrap items-center gap-1.5 text-caption2">
                {#if renameChangedItems.length === 0}
                  <span class="text-text-secondary">{t("rnaseq.renamePreviewNone")}</span>
                {:else}
                  {#each renameChangedItems.slice(0, 4) as item (item.sample)}
                    <span class="inline-flex items-center gap-1 rounded-md bg-surface-2 px-1.5 py-0.5">
                      <span class="text-text-secondary line-through">{item.before}</span>
                      <span>→</span>
                      <span class="font-medium text-accent">{item.after}</span>
                    </span>
                  {/each}
                  {#if renameChangedItems.length > 4}
                    <span class="text-text-secondary">
                      +{renameChangedItems.length - 4}
                    </span>
                  {/if}
                {/if}
              </div>
              <button
                type="button"
                class="mynx-btn h-7 px-2 text-footnote"
                onclick={resetLabelsNow}
              >
                <IconRotate2 size={12} stroke={1.75} aria-hidden="true" />
                {t("rnaseq.renameResetBtn")}
              </button>
              <button
                type="button"
                class="mynx-btn mynx-btn-primary h-7 px-2.5 text-footnote"
                disabled={renameChangedItems.length === 0}
                onclick={applyBatchRenameNow}
              >
                <IconCheck size={12} stroke={1.75} aria-hidden="true" />
                {t("rnaseq.renameApplyCount", { count: renameChangedItems.length })}
              </button>
            </div>
          </div>
        {/if}

        <!-- Context-aware One-Click Bulk Grouping Bar (works in BOTH Table & Board views!) -->
        {#if selectedRows.length > 0}
          <div class="flex flex-col gap-2 rounded-lg border border-accent/40 bg-selected px-2.5 py-2 text-footnote">
            <div class="flex flex-wrap items-center gap-1.5">
              <span class="font-semibold text-accent">
                {t("rnaseq.bulkSelectedCount", { count: selectedRows.length })}
              </span>

              <!-- 1-click existing group assignment pills -->
              {#if groupNames.length > 0}
                <span class="text-caption2 text-text-secondary">{t("rnaseq.quickMoveTo")}:</span>
                {#each groupNames as g (g)}
                  <button
                    type="button"
                    class="inline-flex items-center gap-1.5 rounded-full border border-border bg-surface px-2.5 py-0.5 text-footnote font-medium transition-colors hover:border-accent hover:text-accent"
                    onclick={() => quickAssignSelectedToGroup(g)}
                  >
                    <span
                      class="h-2 w-2 shrink-0 rounded-full"
                      style={`background-color: ${groupDotColor(g)}`}
                      aria-hidden="true"
                    ></span>
                    {g}
                  </button>
                {/each}
              {/if}

              <!-- 1-step type new group name & press Enter -->
              <div class="inline-flex items-center gap-1">
                <input
                  type="text"
                  class="mynx-input h-6 w-36 px-2 text-footnote"
                  bind:value={quickNewGroupName}
                  placeholder={t("rnaseq.quickNewGroupPlaceholder")}
                  aria-label={t("rnaseq.quickNewGroupPlaceholder")}
                  onkeydown={(e) => {
                    if (e.key === "Enter") quickCreateGroupFromSelection();
                  }}
                />
                <button
                  type="button"
                  class="mynx-btn mynx-btn-primary h-6 px-2 text-footnote"
                  disabled={!quickNewGroupName.trim()}
                  onclick={quickCreateGroupFromSelection}
                >
                  <IconFolderPlus size={12} stroke={1.75} aria-hidden="true" />
                  {t("rnaseq.quickCreateGroupBtn")}
                </button>
              </div>

              <!-- 1-click single-replicate: each selected sample becomes its own group -->
              <button
                type="button"
                class="mynx-btn h-6 px-2 text-footnote"
                title={t("rnaseq.eachOwnGroupHint")}
                onclick={quickMakeIndividualGroups}
              >
                <IconUsersGroup size={12} stroke={1.75} aria-hidden="true" />
                {t("rnaseq.eachOwnGroupBtn")}
              </button>

              {#if batchNames.length > 0}
                <span class="mx-0.5 h-3.5 w-px bg-separator" aria-hidden="true"></span>
                <span class="text-caption2 text-text-secondary">{t("rnaseq.batch")}:</span>
                {#each batchNames as b (b)}
                  <button
                    type="button"
                    class="mynx-btn h-6 px-2 text-footnote"
                    onclick={() => quickAssignSelectedToBatch(b)}
                  >
                    {b}
                  </button>
                {/each}
              {/if}

              <div class="ml-auto flex items-center gap-1">
                <button
                  type="button"
                  class="mynx-btn h-6 px-2 text-footnote"
                  onclick={quickUnassignSelected}
                >
                  {t("rnaseq.bulkUnassign")}
                </button>
                <button
                  type="button"
                  class="mynx-btn h-6 px-2 text-footnote"
                  onclick={() => (selectedRows = [])}
                >
                  {t("common.clear")}
                </button>
              </div>
            </div>
          </div>
        {/if}
      </div>

      {#if sampleView === "table"}
        <div class="max-h-[440px] overflow-auto">
          <table class="w-full text-left text-callout">
            <thead class="sticky top-0 z-10 border-b border-separator bg-elevated/95 text-footnote text-text-secondary backdrop-blur">
              <tr>
                <th class="w-8 px-2.5 py-2">
                  <input
                    type="checkbox"
                    checked={allVisibleSelected}
                    aria-label={t("rnaseq.selectAllSamples")}
                    onchange={toggleAllVisible}
                  />
                </th>
                <th class="px-2 py-2 font-medium">{t("rnaseq.colSample")}</th>
                <th class="px-2 py-2 font-medium">{t("rnaseq.colDisplayName")}</th>
                <th class="px-2 py-2 font-medium">{t("rnaseq.colGroup")}</th>
                {#if batchNames.length > 0}
                  <th class="px-2 py-2 font-medium">{t("rnaseq.colBatch")}</th>
                {/if}
                <th class="px-2 py-2 text-right font-medium">{t("rnaseq.colTotalReads")}</th>
                <th class="px-2 py-2 text-right font-medium">{t("rnaseq.colDetectedGenes")}</th>
              </tr>
            </thead>
            <tbody class="divide-y divide-separator">
              {#if visibleSamples.length === 0}
                <tr>
                  <td
                    colspan={batchNames.length > 0 ? 7 : 6}
                    class="px-3 py-6 text-center text-footnote text-text-secondary"
                  >
                    {t("rnaseq.noMatchingSamples")}
                  </td>
                </tr>
              {/if}
              {#each visibleSamples as sample, idx (sample)}
                {@const grp = sampleGroupMap[sample] ?? ""}
                {@const bch = sampleBatchMap[sample] ?? ""}
                {@const lib = data?.librarySizes?.[sample] ?? 0}
                {@const nz = data?.nonzeroCounts?.[sample] ?? 0}
                {@const checked = selectedSet.has(sample)}
                {@const customLabel = cfg.sample_labels[sample] ?? ""}
                <tr class="transition-colors {checked ? 'bg-selected/70' : 'hover:bg-hover'}">
                  <td class="px-2.5 py-1.5">
                    <input
                      type="checkbox"
                      {checked}
                      aria-label={sample}
                      onclick={(e) => toggleSampleSelection(sample, idx, e.shiftKey)}
                    />
                  </td>
                  <td class="px-2 py-1.5 font-medium">
                    <button
                      type="button"
                      class="flex w-full items-center gap-1.5 text-left"
                      onclick={(e) => toggleSampleSelection(sample, idx, e.shiftKey)}
                    >
                      <span
                        class="h-2 w-2 shrink-0 rounded-full"
                        style={`background-color: ${grp ? groupDotColor(grp) : 'transparent'}`}
                        aria-hidden="true"
                      ></span>
                      <span class="mynx-truncate max-w-[190px]" title={sample}>{sample}</span>
                    </button>
                  </td>
                  <td class="px-2 py-1.5">
                    <div class="relative flex items-center">
                      <input
                        bind:this={labelInputEls[sample]}
                        type="text"
                        class="mynx-input h-7 w-full min-w-[120px] {customLabel ? 'pr-6' : ''}"
                        value={customLabel}
                        placeholder={sample}
                        aria-label={t("rnaseq.sampleLabelAria", { name: sample })}
                        oninput={(e) => setSampleLabel(sample, e.currentTarget.value)}
                        onkeydown={(e) => handleLabelKeydown(e, idx)}
                        onpaste={(e) => handleLabelPaste(e, idx)}
                      />
                      {#if customLabel}
                        <button
                          type="button"
                          class="absolute right-1.5 text-text-secondary hover:text-text"
                          aria-label={t("common.clear")}
                          title={t("rnaseq.renameResetBtn")}
                          onclick={() => setSampleLabel(sample, "")}
                        >
                          <IconX size={11} stroke={2} aria-hidden="true" />
                        </button>
                      {/if}
                    </div>
                  </td>
                  <td class="px-2 py-1.5">
                    <select
                      class="mynx-input h-7 w-full min-w-[130px]"
                      value={grp}
                      aria-label={t("rnaseq.colGroup")}
                      onchange={(e) => setSampleGroup(sample, e.currentTarget.value)}
                    >
                      <option value="">— {t("rnaseq.unassignedIgnored")} —</option>
                      {#each groupNames as g (g)}
                        <option value={g}>{g}</option>
                      {/each}
                      <option value="__new_self__">+ {t("rnaseq.newGroupForSample")}</option>
                    </select>
                  </td>
                  {#if batchNames.length > 0}
                    <td class="px-2 py-1.5">
                      <select
                        class="mynx-input h-7 w-full min-w-[100px]"
                        value={bch}
                        aria-label={t("rnaseq.colBatch")}
                        onchange={(e) => setSampleBatch(sample, e.currentTarget.value)}
                      >
                        <option value="">—</option>
                        {#each batchNames as b (b)}
                          <option value={b}>{b}</option>
                        {/each}
                      </select>
                    </td>
                  {/if}
                  <td class="mynx-num px-2 py-1.5 text-right text-footnote text-text-secondary">
                    {lib > 0 ? formatReadCount(lib) : "—"}
                  </td>
                  <td class="mynx-num px-2 py-1.5 text-right text-footnote text-text-secondary">
                    {nz > 0 ? nz.toLocaleString() : "—"}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
        <div class="border-t border-separator bg-surface-2/25 px-3 py-1.5 text-caption2 text-text-secondary">
          {t("rnaseq.sampleWorkbenchTip")}
        </div>
      {:else}
        <!-- Apple-style Direct-Manipulation Sample & Group Canvas (Default) -->
        <div class="grid grid-cols-1 gap-3 p-3 lg:grid-cols-[minmax(240px,0.95fr)_minmax(0,2.05fr)]">
          <!-- Left: Sample Pool (double-click to rename, drag to group) -->
          <div
            data-drop-pool="true"
            class="flex flex-col gap-2 rounded-xl border p-3 transition-colors {dragOver === 'pool' &&
            dragKind === 'sample'
              ? 'border-accent bg-accent/10'
              : 'border-border bg-surface-2/35'}"
            role="region"
            aria-label={t("rnaseq.unassigned")}
          >
            <div class="flex items-center gap-2">
              <span class="text-callout font-semibold">{t("rnaseq.samplePoolTitle")}</span>
              <span class="mynx-badge mynx-badge-queued mynx-num">{visiblePool.length}</span>
              {#if visiblePool.length > 0}
                <button
                  type="button"
                  class="mynx-link ml-auto text-caption2"
                  onclick={() => {
                    const next = new SvelteSet(selectedRows);
                    for (const s of visiblePool) next.add(s);
                    selectedRows = [...next];
                  }}
                >
                  {t("rnaseq.selectAll")}
                </button>
              {/if}
            </div>
            <p class="text-caption2 text-text-secondary">
              {selectedRows.length > 0
                ? t("rnaseq.boardMultiSelectedHint", { count: selectedRows.length })
                : t("rnaseq.applePoolHint")}
            </p>
            <div class="flex max-h-[420px] flex-col gap-1.5 overflow-y-auto pr-0.5">
              {#if visiblePool.length === 0}
                <div class="rounded-lg border border-dashed border-border px-3 py-5 text-center text-footnote text-text-secondary">
                  {pool.length === 0 ? t("rnaseq.allAssigned") : t("rnaseq.noMatchingSamples")}
                </div>
              {:else}
                {#each visiblePool as sample, idx (sample)}
                  {@const disp = sampleDisplay(sample)}
                  {@const renamed = disp !== sample}
                  {@const isSelected = selectedSet.has(sample)}
                  {@const lib = data?.librarySizes?.[sample] ?? 0}
                  {#if editingBoardSample === sample}
                    <div class="rounded-lg border border-accent bg-surface px-2.5 py-1.5">
                      <input
                        type="text"
                        class="mynx-input h-6 w-full px-1.5 text-callout"
                        bind:value={editingBoardSampleVal}
                        use:focusSelect
                        onblur={commitEditBoardSample}
                        onkeydown={(e) => {
                          if (e.key === "Enter") commitEditBoardSample();
                          if (e.key === "Escape") editingBoardSample = null;
                        }}
                      />
                      <div class="mt-0.5 flex items-center justify-between text-caption2 text-text-tertiary">
                        <span class="mynx-mono mynx-truncate">{t("rnaseq.rawNameKeepHint", { raw: sample })}</span>
                      </div>
                    </div>
                  {:else}
                    <div
                      role="listitem"
                      onpointerdown={(e) => startSamplePointerDrag(e, sample)}
                      class="group flex cursor-grab select-none items-center gap-2 rounded-lg border px-2.5 py-1.5 transition-colors active:cursor-grabbing {ptrDrag?.active &&
                      ptrDrag.kind === 'sample' &&
                      ptrDrag.samples.includes(sample)
                        ? 'opacity-45'
                        : ''} {isSelected
                        ? 'border-accent bg-selected'
                        : 'border-border bg-surface hover:border-accent/50'}"
                    >
                      <IconGripVertical
                        size={13}
                        stroke={1.75}
                        class="shrink-0 text-text-tertiary"
                        aria-hidden="true"
                      />
                      <button
                        type="button"
                        class="flex min-w-0 flex-1 flex-col items-start text-left"
                        title={renamed ? t("rnaseq.renamedTooltip", { raw: sample }) : t("rnaseq.dblClickRenameHint")}
                        onclick={(e) => toggleSampleSelection(sample, idx, e.shiftKey, visiblePool)}
                        ondblclick={() => startEditBoardSample(sample)}
                      >
                        <span class="mynx-truncate w-full text-callout font-medium text-text">
                          {disp}
                        </span>
                        {#if renamed}
                          <span class="mynx-mono mynx-truncate w-full text-caption2 text-text-tertiary">
                            {sample}
                          </span>
                        {/if}
                      </button>
                      {#if lib > 0}
                        <span class="mynx-num shrink-0 text-caption2 text-text-tertiary">
                          {formatReadCount(lib)}
                        </span>
                      {/if}
                      {#if renamed}
                        <button
                          type="button"
                          data-no-drag
                          class="shrink-0 text-text-tertiary opacity-0 transition-opacity hover:text-text group-hover:opacity-100 focus:opacity-100"
                          title={t("rnaseq.renameResetBtn")}
                          aria-label={t("rnaseq.renameResetBtn")}
                          onclick={(e) => {
                            e.stopPropagation();
                            setSampleLabel(sample, "");
                          }}
                        >
                          <IconRotate2 size={12} stroke={1.75} aria-hidden="true" />
                        </button>
                      {/if}
                    </div>
                  {/if}
                {/each}
              {/if}
            </div>
          </div>

          <!-- Right: Draggable Group Cards + Drop-to-Create-Group Zone -->
          <div class="flex flex-col gap-2">
            <div class="flex flex-wrap items-center justify-between gap-2 px-0.5">
              <span class="text-footnote font-medium text-text-secondary">
                {t("rnaseq.appleGroupsHint")}
              </span>
              <span class="text-caption2 text-text-tertiary">
                {t("rnaseq.appleOrderHint")}
              </span>
            </div>

            <div class="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
              {#each groupNames as name (name)}
                {@const members = cfg.groups[name] ?? []}
                {@const isGroupDragTargetBefore =
                  groupDropHint?.name === name && groupDropHint.side === "before"}
                {@const isGroupDragTargetAfter =
                  groupDropHint?.name === name && groupDropHint.side === "after"}
                <div
                  role="group"
                  aria-label={t("rnaseq.groupNameAria", { name })}
                  data-drop-group={name}
                  onpointerdown={(e) => startGroupPointerDrag(e, name)}
                  class="group/card relative flex select-none flex-col gap-2 rounded-xl border p-3 transition-all {draggingGroup ===
                  name
                    ? 'opacity-45'
                    : ''} {dragOver === name && dragKind === 'sample'
                    ? 'border-accent bg-accent/10'
                    : 'border-border bg-surface'} {isGroupDragTargetBefore
                    ? 'border-l-2 border-l-accent'
                    : ''} {isGroupDragTargetAfter ? 'border-r-2 border-r-accent' : ''}"
                >
                  <!-- Group card header: grip handle + color dot + double-click title + n badge -->
                  <div class="flex items-center gap-1.5">
                    <span
                      class="cursor-grab text-text-tertiary hover:text-text active:cursor-grabbing"
                      title={t("rnaseq.dragGroupOrderHint")}
                    >
                      <IconGripVertical size={14} stroke={1.75} aria-hidden="true" />
                    </span>
                    <span
                      class="h-2.5 w-2.5 shrink-0 rounded-full"
                      style={`background-color: ${groupDotColor(name)}`}
                      aria-hidden="true"
                    ></span>
                    {#if editingGroup === name}
                      <input
                        type="text"
                        class="mynx-input h-6 min-w-0 flex-1 px-1.5 text-callout font-semibold"
                        bind:value={editingGroupVal}
                        use:focusSelect
                        onblur={commitRenameGroup}
                        onkeydown={(e) => {
                          if (e.key === "Enter") commitRenameGroup();
                          if (e.key === "Escape") editingGroup = null;
                        }}
                      />
                    {:else}
                      <button
                        type="button"
                        class="mynx-truncate min-w-0 flex-1 text-left text-callout font-semibold text-text hover:text-accent"
                        title={t("rnaseq.dblClickRenameGroupHint")}
                        ondblclick={() => startRenameGroup(name)}
                      >
                        {name}
                      </button>
                    {/if}
                    <span
                      class="mynx-badge mynx-num shrink-0 {members.length >= 2
                        ? 'mynx-badge-success'
                        : 'mynx-badge-queued'}"
                    >
                      n={members.length}
                    </span>
                    {#if selectedRows.length > 0}
                      <button
                        type="button"
                        data-no-drag
                        class="mynx-btn mynx-btn-primary h-6 px-2 text-caption2"
                        aria-label={t("rnaseq.assignSelectedToGroup", { name })}
                        onclick={() => quickAssignSelectedToGroup(name)}
                      >
                        <IconPlus size={11} stroke={2} aria-hidden="true" />
                        {selectedRows.length}
                      </button>
                    {/if}
                    <button
                      type="button"
                      data-no-drag
                      class="shrink-0 rounded p-0.5 text-text-tertiary opacity-0 transition-opacity hover:text-danger group-hover/card:opacity-100 focus:opacity-100"
                      aria-label={t("rnaseq.deleteGroup")}
                      title={t("rnaseq.deleteGroup")}
                      onclick={() => void deleteGroupWithConfirm(name)}
                    >
                      <IconTrash size={13} stroke={1.75} aria-hidden="true" />
                    </button>
                  </div>

                  <!-- Group member cards (double-click to rename, drag to move/reorder) -->
                  <div class="flex min-h-[44px] flex-col gap-1.5">
                    {#if members.length === 0}
                      <div class="flex flex-1 items-center justify-center rounded-lg border border-dashed border-border/80 px-2 py-2.5 text-caption2 text-text-tertiary">
                        {t("rnaseq.groupDropHint")}
                      </div>
                    {:else}
                      {#each members as sample, mIdx (sample)}
                        {@const disp = sampleDisplay(sample)}
                        {@const renamed = disp !== sample}
                        {#if editingBoardSample === sample}
                          <div class="rounded-lg border border-accent bg-surface-2/40 px-2 py-1">
                            <input
                              type="text"
                              class="mynx-input h-6 w-full px-1.5 text-callout"
                              bind:value={editingBoardSampleVal}
                              use:focusSelect
                              onblur={commitEditBoardSample}
                              onkeydown={(e) => {
                                if (e.key === "Enter") commitEditBoardSample();
                                if (e.key === "Escape") editingBoardSample = null;
                              }}
                            />
                            <span class="mynx-mono mt-0.5 block text-caption2 text-text-tertiary">
                              {t("rnaseq.rawNameKeepHint", { raw: sample })}
                            </span>
                          </div>
                        {:else}
                          <div
                            role="listitem"
                            data-drop-sample={sample}
                            data-drop-sample-group={name}
                            onpointerdown={(e) => startSamplePointerDrag(e, sample)}
                            class="group/item flex cursor-grab select-none items-center gap-1.5 rounded-lg border px-2 py-1 transition-colors active:cursor-grabbing {ptrDrag?.active &&
                            ptrDrag.kind === 'sample' &&
                            ptrDrag.samples.includes(sample)
                              ? 'opacity-45'
                              : ''} {dragOverSample === sample
                              ? 'border-t-2 border-t-accent bg-accent/10'
                              : selectedSet.has(sample)
                                ? 'border-accent bg-selected'
                                : 'border-border/80 bg-surface-2/45 hover:border-accent/50'}"
                          >
                            <IconGripVertical
                              size={12}
                              stroke={1.75}
                              class="shrink-0 text-text-tertiary"
                              aria-hidden="true"
                            />
                            <button
                              type="button"
                              class="flex min-w-0 flex-1 flex-col items-start text-left"
                              title={renamed
                                ? t("rnaseq.renamedTooltip", { raw: sample })
                                : t("rnaseq.dblClickRenameHint")}
                              onclick={(e) => toggleSampleSelection(sample, mIdx, e.shiftKey, members)}
                              ondblclick={() => startEditBoardSample(sample)}
                            >
                              <span class="mynx-truncate w-full text-footnote font-medium text-text">
                                {disp}
                              </span>
                              {#if renamed}
                                <span class="mynx-mono mynx-truncate w-full text-caption2 text-text-tertiary">
                                  {sample}
                                </span>
                              {/if}
                            </button>
                            {#if renamed}
                              <button
                                type="button"
                                data-no-drag
                                class="shrink-0 text-text-tertiary opacity-0 transition-opacity hover:text-text group-hover/item:opacity-100 focus:opacity-100"
                                title={t("rnaseq.renameResetBtn")}
                                aria-label={t("rnaseq.renameResetBtn")}
                                onclick={(e) => {
                                  e.stopPropagation();
                                  setSampleLabel(sample, "");
                                }}
                              >
                                <IconRotate2 size={11} stroke={1.75} aria-hidden="true" />
                              </button>
                            {/if}
                            <button
                              type="button"
                              data-no-drag
                              class="shrink-0 text-text-tertiary opacity-0 transition-opacity hover:text-danger group-hover/item:opacity-100 focus:opacity-100"
                              aria-label={t("rnaseq.removeSample")}
                              title={t("rnaseq.bulkUnassign")}
                              onclick={(e) => {
                                e.stopPropagation();
                                unassignSample(sample);
                              }}
                            >
                              <IconX size={11} stroke={2} aria-hidden="true" />
                            </button>
                          </div>
                        {/if}
                      {/each}
                    {/if}
                  </div>
                </div>
              {/each}

              <!-- Drop-to-Create-New-Group Card (pure Apple direct manipulation!) -->
              <div
                role="region"
                data-drop-new-group="true"
                aria-label={t("rnaseq.dropToNewGroupTitle")}
                class="flex min-h-[104px] flex-col items-center justify-center gap-1.5 rounded-xl border border-dashed p-4 text-center transition-colors {dragOver ===
                '__new__'
                  ? 'border-accent bg-accent/10 text-accent'
                  : 'border-border bg-surface-2/20 text-text-secondary hover:border-accent/60'}"
              >
                {#if addingBoardGroup}
                  <div class="flex w-full max-w-[220px] flex-col gap-1.5">
                    <input
                      type="text"
                      class="mynx-input h-7 w-full text-center text-callout"
                      bind:value={boardNewGroupVal}
                      use:focusSelect
                      placeholder={t("rnaseq.newGroupPlaceholder")}
                      aria-label={t("rnaseq.newGroupPlaceholder")}
                      onblur={commitBoardNewGroup}
                      onkeydown={(e) => {
                        if (e.key === "Enter") commitBoardNewGroup();
                        if (e.key === "Escape") {
                          boardNewGroupVal = "";
                          addingBoardGroup = false;
                        }
                      }}
                    />
                  </div>
                {:else}
                  <button
                    type="button"
                    class="flex h-full w-full flex-col items-center justify-center gap-1"
                    onclick={() => (addingBoardGroup = true)}
                  >
                    <IconFolderPlus size={20} stroke={1.6} aria-hidden="true" />
                    <span class="text-callout font-medium">
                      {dragOver === "__new__"
                        ? t("rnaseq.dropToNewGroupActive")
                        : t("rnaseq.dropToNewGroupTitle")}
                    </span>
                    <span class="text-caption2 text-text-tertiary">
                      {t("rnaseq.dropToNewGroupSub")}
                    </span>
                  </button>
                {/if}
              </div>
            </div>
          </div>
        </div>
      {/if}
    </section>
  {/if}

  <!-- ── 3. Collapsible Raw Counts Preview ────────────────────────────── -->
  {#if data && data.previewColumns.length > 0}
    <details class="mynx-card">
      <summary class="flex cursor-pointer items-center gap-2 px-3 py-2 text-callout font-semibold">
        <IconTable size={15} stroke={1.75} aria-hidden="true" />
        <span>{t("rnaseq.preview")}</span>
        <span class="mynx-badge mynx-badge-queued mynx-num ml-auto">
          {t("rnaseq.previewCols", { count: data.previewColumns.length })}
        </span>
      </summary>
      <div class="overflow-x-auto border-t border-separator p-3">
        <table class="w-full text-left text-callout">
          <thead>
            <tr class="border-b border-separator text-footnote text-text-secondary">
              {#each data.previewColumns as column (column)}
                <th class="px-2 py-1 font-medium">{column}</th>
              {/each}
            </tr>
          </thead>
          <tbody class="divide-y divide-separator">
            {#each data.preview as row, i (i)}
              <tr>
                {#each data.previewColumns as column, ci (column)}
                  <td class="px-2 py-1 {ci > 0 ? 'mynx-num' : 'font-medium'}">
                    {String(row[column] ?? "")}
                  </td>
                {/each}
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    </details>
  {/if}

  <!-- ── 4. Next-Step Guidance Bar ────────────────────────────────────── -->
  <section class="mynx-card flex flex-wrap items-center justify-between gap-2.5 px-3 py-2.5">
    <div class="flex min-w-0 items-center gap-2 text-footnote">
      <span
        class="mynx-badge shrink-0 {canProceedToDesign ? 'mynx-badge-success' : 'mynx-badge-queued'}"
      >
        {canProceedToDesign ? t("rnaseq.stepReadyBadge") : t("rnaseq.nextStepLabel")}
      </span>
      <span class="text-text-secondary">
        {#if !hasData}
          {t("rnaseq.nextHintNeedImport")}
        {:else if nonEmptyGroupCount < 2}
          {t("rnaseq.nextHintNeedGroups", { count: nonEmptyGroupCount })}
        {:else}
          {t("rnaseq.nextHintToDesign", { groups: nonEmptyGroupCount, samples: assignedCount })}
        {/if}
      </span>
    </div>
    <button
      type="button"
      class="mynx-btn ml-auto {canProceedToDesign ? 'mynx-btn-primary' : 'text-text-secondary'}"
      onclick={proceedToDesign}
    >
      <span>{t("rnaseq.nextBtnDesign")}</span>
      <IconArrowRight size={14} stroke={1.8} aria-hidden="true" />
    </button>
  </section>

  <!-- Floating Apple-style Pointer Drag Ghost (works cleanly inside Tauri WebView2) -->
  {#if ptrDrag?.active}
    <div
      use:portalToBody
      class="pointer-events-none fixed z-50 flex select-none items-center gap-2 rounded-xl border border-accent bg-elevated/95 px-3 py-1.5 text-callout font-medium text-text shadow-lg backdrop-blur"
      style={`left: ${ptrDrag.x + 12}px; top: ${ptrDrag.y + 12}px;`}
      aria-hidden="true"
    >
      <IconGripVertical size={13} stroke={1.75} class="text-accent" />
      <span class="max-w-[180px] truncate">{ptrDrag.label}</span>
      {#if ptrDrag.kind === "sample" && ptrDrag.samples.length > 1}
        <span class="mynx-badge mynx-badge-running mynx-num">+{ptrDrag.samples.length}</span>
      {/if}
    </div>
  {/if}
</div>

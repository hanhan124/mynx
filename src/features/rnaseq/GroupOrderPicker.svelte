<script lang="ts">
  import IconArrowDown from "@tabler/icons-svelte/icons/arrow-down";
  import IconArrowUp from "@tabler/icons-svelte/icons/arrow-up";
  import IconCheck from "@tabler/icons-svelte/icons/check";
  import IconGripVertical from "@tabler/icons-svelte/icons/grip-vertical";
  import IconRotate2 from "@tabler/icons-svelte/icons/rotate-2";
  import { onDestroy } from "svelte";
  import { t } from "../../app/i18n.svelte";
  import {
    normalizeGroupSpec,
    orderedGroupsForSpec,
    type GroupOrderEntry,
  } from "./model.js";

  let {
    groupNames,
    groupsMap,
    samples = null,
    clusterColumns,
    showModeSwitch = true,
    onSamplesChange,
    onClusterColumnsChange,
  }: {
    groupNames: string[];
    groupsMap: Record<string, string[]>;
    samples?: string[] | null;
    clusterColumns: boolean;
    showModeSwitch?: boolean;
    onSamplesChange: (next: string[] | null) => void;
    onClusterColumnsChange: (next: boolean) => void;
  } = $props();

  const entries = $derived(orderedGroupsForSpec(groupNames, samples));
  const includedSampleCount = $derived(
    entries
      .filter((e) => e.included)
      .reduce((acc, e) => acc + (groupsMap?.[e.group]?.length ?? 0), 0),
  );
  const isCustomSpec = $derived(Array.isArray(samples) && samples.length > 0);

  // Pointer-event drag state (HTML5 draggable is intercepted by Tauri WebView2 file drop on Windows)
  let listEl = $state<HTMLDivElement | null>(null);
  let dragFrom = $state<number | null>(null);
  let dragOver = $state<number | null>(null);
  let dragActive = $state(false);
  let startY = 0;

  function commit(nextEntries: GroupOrderEntry[]): void {
    onSamplesChange(normalizeGroupSpec(nextEntries, groupNames));
  }

  function canToggleOff(entry: GroupOrderEntry): boolean {
    if (!entry.included) return true;
    const remainingGroups = entries.filter((e) => e.included && e.group !== entry.group);
    if (remainingGroups.length === 0) return false;
    const remainingSamples = remainingGroups.reduce(
      (acc, e) => acc + (groupsMap?.[e.group]?.length ?? 0),
      0,
    );
    return remainingSamples >= 2;
  }

  function toggleGroup(group: string): void {
    const target = entries.find((e) => e.group === group);
    if (!target) return;
    if (target.included && !canToggleOff(target)) return;
    const next = entries.map((e) =>
      e.group === group ? { ...e, included: !e.included } : { ...e },
    );
    commit(next);
  }

  function moveItem(from: number, to: number): void {
    if (from === to || from < 0 || to < 0 || from >= entries.length || to >= entries.length) {
      return;
    }
    const next = entries.map((e) => ({ ...e }));
    const [moved] = next.splice(from, 1);
    next.splice(to, 0, moved);
    commit(next);
  }

  function indexAtClientY(clientY: number): number | null {
    if (!listEl) return null;
    const rows = Array.from(listEl.querySelectorAll<HTMLElement>("[data-group-order-idx]"));
    if (rows.length === 0) return null;
    for (let i = 0; i < rows.length; i += 1) {
      const rect = rows[i].getBoundingClientRect();
      if (clientY < rect.top + rect.height / 2) {
        return i;
      }
    }
    return rows.length - 1;
  }

  function onPointerMove(ev: PointerEvent): void {
    if (dragFrom === null) return;
    if (!dragActive) {
      if (Math.abs(ev.clientY - startY) < 3) return;
      dragActive = true;
    }
    ev.preventDefault();
    const target = indexAtClientY(ev.clientY);
    if (target !== null) dragOver = target;
  }

  function detachPointerListeners(): void {
    window.removeEventListener("pointermove", onPointerMove);
    window.removeEventListener("pointerup", onPointerUp);
    window.removeEventListener("pointercancel", onPointerCancel);
  }

  function onPointerUp(): void {
    const from = dragFrom;
    const to = dragOver;
    const wasActive = dragActive;
    dragFrom = null;
    dragOver = null;
    dragActive = false;
    detachPointerListeners();
    if (wasActive && from !== null && to !== null && from !== to) {
      moveItem(from, to);
    }
  }

  function onPointerCancel(): void {
    dragFrom = null;
    dragOver = null;
    dragActive = false;
    detachPointerListeners();
  }

  function startPointerDrag(index: number, ev: PointerEvent): void {
    if (ev.button !== 0 || entries.length < 2) return;
    const target = ev.target as HTMLElement | null;
    if (target?.closest("button")) return;
    dragFrom = index;
    dragOver = index;
    dragActive = false;
    startY = ev.clientY;
    window.addEventListener("pointermove", onPointerMove, { passive: false });
    window.addEventListener("pointerup", onPointerUp);
    window.addEventListener("pointercancel", onPointerCancel);
  }

  onDestroy(() => {
    detachPointerListeners();
  });
</script>

<div class="flex flex-col gap-2">
  {#if showModeSwitch}
    <div class="flex flex-col gap-1">
      <span class="text-caption2 text-text-secondary">{t("rnaseq.colOrderMode")}</span>
      <div class="grid grid-cols-2 gap-1 rounded-md border border-separator bg-surface-2/50 p-0.5">
        <button
          type="button"
          class="rounded px-2 py-1 text-caption2 font-medium transition-colors {!clusterColumns
            ? 'bg-accent text-on-accent shadow-xs'
            : 'text-text-secondary hover:text-text'}"
          aria-pressed={!clusterColumns}
          onclick={() => onClusterColumnsChange(false)}
        >
          {t("rnaseq.colOrderCustom")}
        </button>
        <button
          type="button"
          class="rounded px-2 py-1 text-caption2 font-medium transition-colors {clusterColumns
            ? 'bg-accent text-on-accent shadow-xs'
            : 'text-text-secondary hover:text-text'}"
          aria-pressed={clusterColumns}
          onclick={() => onClusterColumnsChange(true)}
        >
          {t("rnaseq.colOrderCluster")}
        </button>
      </div>
      {#if clusterColumns}
        <span class="text-caption2 text-text-secondary">{t("rnaseq.colOrderClusterHint")}</span>
      {/if}
    </div>
  {/if}

  {#if groupNames.length > 0}
    <div class="flex flex-col gap-1">
      <div class="flex items-center justify-between gap-2">
        <span class="text-caption2 text-text-secondary">
          {t("rnaseq.groupOrderTitle")} ({entries.filter((e) => e.included).length}/{groupNames.length})
        </span>
        {#if isCustomSpec}
          <button
            type="button"
            class="inline-flex items-center gap-1 text-caption2 text-accent hover:underline"
            onclick={() => onSamplesChange(null)}
          >
            <IconRotate2 size={11} stroke={1.8} aria-hidden="true" />
            {t("rnaseq.groupOrderReset")}
          </button>
        {/if}
      </div>

      <div
        bind:this={listEl}
        class="flex flex-col gap-1"
        role="list"
        aria-label={t("rnaseq.groupOrderTitle")}
      >
        {#each entries as entry, idx (entry.group)}
          {@const count = groupsMap?.[entry.group]?.length ?? 0}
          {@const lockToggle = entry.included && !canToggleOff(entry)}
          {@const isDragging = dragActive && dragFrom === idx}
          {@const isDropTarget = dragActive && dragOver === idx && dragFrom !== idx}
          <div
            role="listitem"
            data-group-order-idx={idx}
            onpointerdown={(e) => startPointerDrag(idx, e)}
            class="flex select-none items-center gap-1.5 rounded-md border px-2 py-1 text-footnote transition-colors {isDropTarget
              ? 'border-accent bg-accent/10'
              : isDragging
                ? 'border-accent/60 bg-surface-2 opacity-75'
                : entry.included
                  ? 'border-separator bg-surface-2/60'
                  : 'border-separator/50 bg-surface-2/20 opacity-60'} {entries.length >= 2
              ? dragActive
                ? 'cursor-grabbing'
                : 'cursor-grab'
              : ''}"
          >
            <span
              class="text-text-tertiary"
              title={t("rnaseq.groupOrderDragHint")}
              aria-hidden="true"
            >
              <IconGripVertical size={13} stroke={1.75} />
            </span>

            <button
              type="button"
              class="flex h-4 w-4 shrink-0 items-center justify-center rounded border transition-colors {entry.included
                ? 'border-accent bg-accent text-on-accent'
                : 'border-separator bg-surface'} {lockToggle ? 'cursor-not-allowed opacity-50' : ''}"
              aria-label={entry.group}
              aria-pressed={entry.included}
              disabled={lockToggle}
              title={lockToggle ? t("rnaseq.groupOrderMinSamplesHint") : undefined}
              onclick={() => toggleGroup(entry.group)}
            >
              {#if entry.included}
                <IconCheck size={11} stroke={2.4} aria-hidden="true" />
              {/if}
            </button>

            <span class="mynx-truncate min-w-0 flex-1 font-medium text-text">{entry.group}</span>
            <span class="mynx-num text-caption2 text-text-secondary">n={count}</span>

            <div class="flex items-center gap-0.5">
              <button
                type="button"
                class="mynx-icon-btn h-5 w-5"
                disabled={idx === 0}
                aria-label={t("rnaseq.moveGroupUp")}
                onclick={() => moveItem(idx, idx - 1)}
              >
                <IconArrowUp size={11} stroke={1.8} aria-hidden="true" />
              </button>
              <button
                type="button"
                class="mynx-icon-btn h-5 w-5"
                disabled={idx === entries.length - 1}
                aria-label={t("rnaseq.moveGroupDown")}
                onclick={() => moveItem(idx, idx + 1)}
              >
                <IconArrowDown size={11} stroke={1.8} aria-hidden="true" />
              </button>
            </div>
          </div>
        {/each}
      </div>

      <span class="text-caption2 text-text-secondary">
        {t("rnaseq.groupOrderDragHint")} · {t("rnaseq.groupOrderSelectedSamples", { count: includedSampleCount })}
      </span>
    </div>
  {/if}
</div>

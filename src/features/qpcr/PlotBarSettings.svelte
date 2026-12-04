<script lang="ts">
  import { tick } from "svelte";
  import IconArrowUp from "@tabler/icons-svelte/icons/arrow-up";
  import IconArrowDown from "@tabler/icons-svelte/icons/arrow-down";
  import IconGripVertical from "@tabler/icons-svelte/icons/grip-vertical";
  import IconPlus from "@tabler/icons-svelte/icons/plus";
  import IconX from "@tabler/icons-svelte/icons/x";
  import Switch from "../../components/Switch.svelte";
  import { t } from "../../app/i18n.svelte.js";
  import type { QpcrBarOptions } from "../../lib/contracts/generated/qpcr/QpcrBarOptions.js";
  import { BAR_COLORS, BAR_SIZES, makeBarOptions, MM_PER_INCH } from "./plot-config.js";
  import { activePlotSource, confirmPlotSamplesIndependent } from "./plot-data.svelte.js";
  import { qpcr, updatePlotBar } from "./state.svelte.js";

  let { source, gene }: { source: ReturnType<typeof activePlotSource>; gene: string } = $props();
  const uid = $props.id();
  const draft = $derived(qpcr.plotBarDraft);
  const options = $derived(draft.barOptions ?? makeBarOptions());
  const automaticYLabel = $derived(draft.yLabel === "Relative expression" || draft.yLabel === "Normalized to TBP");
  const displayedYLabel = $derived(automaticYLabel
    ? source?.reference ? `Normalized to ${source.reference}` : "Relative expression"
    : draft.yLabel);
  const sourceGroups = $derived([...new Set(source?.data.rows.map((row) => row.group))]);
  const sourceGenes = $derived([...new Set(source?.data.rows.map((row) => row.gene))]);
  const geneRows = $derived(source?.data.rows.filter((row) => row.gene === gene) ?? []);
  const groups = $derived([...new Set([...options.groups.filter((group) => sourceGroups.includes(group)), ...sourceGroups])]);
  const hasPoints = $derived(geneRows.some((row) => row.repeats.length > 0));
  const independentConfirmed = $derived(source ? source.independent === true : draft.enableStats);
  const canCompare = $derived(independentConfirmed && (source ? geneRows.filter((row) => row.repeats.length >= 2).length >= 2 : true));
  const canSetStatistics = $derived(independentConfirmed && (source ? source.data.rows.some((row) => row.repeats.length >= 2) : true));
  const summaryMismatch = $derived(geneRows.some((row) => {
    if (!row.repeats.length) return false;
    const mean = row.repeats.reduce((sum, value) => sum + value, 0) / row.repeats.length;
    const differs = (a: number | null, b: number) => a !== null && Math.abs(a - b) > 1e-6 * Math.max(Math.abs(b), Number.EPSILON);
    if (differs(row.average, mean)) return true;
    if (row.repeats.length < 2 || row.stdev === null) return false;
    const variance = row.repeats.reduce((sum, value) => sum + (value - mean) ** 2, 0) / (row.repeats.length - 1);
    return differs(row.stdev, Math.sqrt(variance));
  }));
  const pairs = $derived(draft.customPairs);
  let dragFrom = $state<string | null>(null);
  let dropOn = $state<string | null>(null);
  let announcement = $state("");
  let list = $state<HTMLOListElement>();
  let pointer = -1;
  const sizeNames = ["qpcr.studioStandard", "qpcr.studioNature", "qpcr.studioCell", "qpcr.studioWide"] as const;
  const marginLabels = ["qpcr.studioTop", "qpcr.studioRight", "qpcr.studioBottom", "qpcr.studioLeft"] as const;
  const comparisons = [
    ["all", "qpcr.studioAllPairs"], ["vs_first", "qpcr.studioFirst"], ["vs_last", "qpcr.studioLast"],
    ["vs_control", "qpcr.studioControlMode"], ["adjacent", "qpcr.studioAdjacent"], ["custom", "qpcr.studioCustom"],
  ] as const;
  const methods = [
    ["auto", "qpcr.studioAutoTest"], ["t.test", "qpcr.studioWelch"], ["wilcox.test", "qpcr.studioWilcoxon"],
    ["anova", "qpcr.studioTukey"], ["kruskal.test", "qpcr.studioKruskal"],
  ] as const;

  function update(patch: Partial<QpcrBarOptions>): void {
    updatePlotBar({ barOptions: { ...options, ...patch } });
  }

  function setIndependentSamples(confirmed: boolean): void {
    if (source) confirmPlotSamplesIndependent(confirmed);
    else updatePlotBar({ enableStats: confirmed });
  }

  function pairGroups(scope: string): string[] {
    const eligible = scope === "ALL"
      ? sourceGroups
      : [...new Set(source?.data.rows.filter((row) => row.gene === scope).map((row) => row.group) ?? [])];
    return groups.filter((group) => eligible.includes(group));
  }

  function setPairGene(index: number, scope: string): void {
    const available = pairGroups(scope);
    updatePlotBar({ customPairs: pairs.map((pair, i) => i === index ? {
      ...pair, gene: scope, control: available[0] ?? "", treatment: available[1] ?? "",
    } : pair) });
  }

  async function move(group: string, index: number, direction?: "earlier" | "later"): Promise<void> {
    const from = groups.indexOf(group);
    if (index === from || index < 0 || index >= groups.length || from < 0) return;
    const next = [...groups];
    next.splice(from, 1);
    next.splice(index, 0, group);
    update({ groups: next });
    announcement = t("qpcr.studioReordered", { group, position: index + 1 });
    await tick();
    const item = list?.children.item(index);
    item?.scrollIntoView({ block: "nearest" });
    if (direction) {
      const buttons = item?.querySelectorAll("button");
      const desired = buttons?.[direction === "earlier" ? 0 : 1];
      const alternative = buttons?.[direction === "earlier" ? 1 : 0];
      (desired?.disabled ? alternative : desired)?.focus({ preventScroll: true });
    }
  }

  function beginGroupDrag(event: PointerEvent, group: string): void {
    if (event.button !== 0 || pointer !== -1) return;
    pointer = event.pointerId;
    dragFrom = group;
    if (event.currentTarget instanceof HTMLElement) event.currentTarget.setPointerCapture(pointer);
  }

  function trackGroupDrag(event: PointerEvent): void {
    if (event.pointerId !== pointer || !list) return;
    const rows = [...list.children];
    const index = rows.findIndex((item) => {
      const { top, height } = item.getBoundingClientRect();
      return event.clientY < top + height / 2;
    });
    dropOn = groups[index < 0 ? groups.length - 1 : index];
  }

  function endGroupDrag(event?: PointerEvent): void {
    if (event && event.pointerId !== pointer) return;
    if (event?.type === "pointerup" && dragFrom !== null && dropOn !== null) {
      void move(dragFrom, groups.indexOf(dropOn));
    }
    pointer = -1;
    dragFrom = null;
    dropOn = null;
  }

  function addPair(): void {
    const next = groups.flatMap((control, i) => groups.slice(i + 1).map((treatment) => ({ gene: "ALL", control, treatment })))
      .find((p) => !pairs.some((item) => (item.control === p.control && item.treatment === p.treatment)
        || (item.control === p.treatment && item.treatment === p.control)));
    if (next) updatePlotBar({ customPairs: [...pairs, next] });
  }

  function editPair(index: number, field: "control" | "treatment", value: string): void {
    updatePlotBar({ customPairs: pairs.map((pair, i) => i === index ? { ...pair, [field]: value } : pair) });
  }
</script>

{#snippet numberField(label: string, value: number, set: (value: number) => void, min = 0, max = 100, step = 0.1)}
  <label class="flex min-w-0 flex-col gap-1 text-footnote">
    <span>{label}</span>
    <input class="mynx-input min-w-0 w-full" type="number" {value} {min} {max} {step}
      onchange={(event) => {
        const input = event.currentTarget;
        if (Number.isFinite(input.valueAsNumber)) set(Math.min(max, Math.max(min, input.valueAsNumber)));
        else input.value = String(value);
      }} />
  </label>
{/snippet}

{#snippet textField(label: string, value: string, set: (value: string) => void, placeholder = "")}
  <label class="flex min-w-0 flex-col gap-1 text-footnote">
    <span>{label}</span>
    <input class="mynx-input min-w-0 w-full" type="text" {value} {placeholder} oninput={(event) => set(event.currentTarget.value)} />
  </label>
{/snippet}

{#snippet switchField(label: string, checked: boolean, set: (value: boolean) => void, disabled = false, descriptionId = "")}
  <div class="flex items-center justify-between gap-3 text-callout">
    <span>{label}</span>
    <Switch {checked} {label} {disabled} descriptionId={descriptionId || undefined} onchange={set} class="shrink-0" />
  </div>
{/snippet}

{#snippet help(id: string, label: string)}
  <span class="group relative inline-flex">
    <button type="button" class="mynx-btn mynx-btn-compact" aria-label={label} aria-describedby={uid + id}>?</button>
    <span id={uid + id} role="tooltip" class="pointer-events-none absolute left-0 top-full z-10 hidden w-48 rounded-md border border-border bg-surface p-2 text-footnote text-text group-hover:block group-focus-within:block">{label}</span>
  </span>
{/snippet}

{#snippet selectField(label: string, value: string, set: (value: string) => void, values: readonly (readonly [string, string])[])}
  <label class="flex min-w-0 flex-col gap-1 text-footnote">
    <span>{label}</span>
    <select class="mynx-input min-w-0 w-full" {value} onchange={(event) => set(event.currentTarget.value)}>
      {#each values as [key, text] (key)}<option value={key}>{text}</option>{/each}
    </select>
  </label>
{/snippet}

{#snippet colorField(label: string, value: string, set: (value: string) => void)}
  <label class="flex min-w-0 items-center gap-2 text-footnote">
    <input class="mynx-input h-8 w-10 shrink-0" type="color" {value} oninput={(event) => set(event.currentTarget.value)} />
    <span>{label}</span>
  </label>
{/snippet}

<svelte:window onkeydown={(event) => { if (event.key === "Escape" && dragFrom !== null) endGroupDrag(); }} />

<div class="flex min-w-0 flex-col divide-y divide-border rounded-lg border border-border">
  <details open>
    <summary class="cursor-pointer px-3 py-2 text-callout font-semibold">{t("qpcr.studioBasics")}</summary>
    <div class="flex flex-col gap-3 px-3 pb-3">
      <div class="grid grid-cols-[1fr_auto] items-center gap-2">
        {@render switchField(t("qpcr.showRawPoints"), draft.showRawPoints && hasPoints, (v) => updatePlotBar({ showRawPoints: v }), !hasPoints)}
        {@render help("points", t("qpcr.studioPointHint"))}
      </div>
      {#if draft.showRawPoints && hasPoints}
        <div class="grid grid-cols-2 gap-3">
          {@render numberField(t("qpcr.studioPointSize"), options.pointSize, (v) => update({ pointSize: v }), 0.1, 12)}
          {@render numberField(t("qpcr.studioJitter"), options.pointJitter, (v) => update({ pointJitter: v }), 0, 0.45, 0.01)}
          {@render colorField(t("qpcr.studioPointColor"), options.pointColor, (v) => update({ pointColor: v }))}
        </div>
      {/if}
      {@render switchField(t("qpcr.studioBrackets"), draft.showStats && canCompare, (v) => updatePlotBar({ showStats: v }), !canCompare)}
      {#if source?.independent !== false}
        {@render switchField(t("qpcr.studioIndependentSamples"), independentConfirmed, setIndependentSamples, source !== null && !hasPoints, uid + "independentSamplesHint")}
        <p id={uid + "independentSamplesHint"} class="text-footnote text-text-secondary">{independentConfirmed ? t("qpcr.studioIndependentAssumption") : t("qpcr.studioIndependentSamplesHint")}</p>
      {/if}
      {#if !independentConfirmed}
        <p id={uid + "statAvailability"} class="text-footnote text-text-secondary">
          {source?.independent === false ? t("qpcr.studioTechnical") : t("qpcr.studioIndependentSamplesRequired")}
        </p>
      {/if}
      {#if source}
        {#if source.independent !== false && independentConfirmed}
          <p id={uid + "statAvailability"} class="text-footnote text-text-secondary">
            {!hasPoints ? t("qpcr.studioNoRepeats") : !canCompare ? t("qpcr.studioFewRepeats") : t("qpcr.studioStatsReport")}
          </p>
        {/if}
        {#if summaryMismatch}
          <p class="text-footnote text-warning" role="status">{t("qpcr.studioSummaryMismatch")}</p>
        {/if}
      {/if}
      <fieldset disabled={!canSetStatistics} aria-describedby={!canSetStatistics ? uid + "statAvailability" : undefined} class="flex min-w-0 flex-col gap-3 disabled:opacity-55">
        <legend class="sr-only">{t("qpcr.studioStatDetails")}</legend>
        <div class="grid grid-cols-[1fr_auto] items-end gap-2">
          {@render selectField(t("qpcr.sigMode"), draft.sigMode, (v) => updatePlotBar({ sigMode: v }), comparisons.map(([key, label]) => [key, t(label)]))}
          {@render help("comparisons", t("qpcr.studioComparisonHint"))}
        </div>
        {#if draft.sigMode === "vs_control"}
          {@render selectField(t("qpcr.controlGroup"), draft.controlGroup,
            (v) => updatePlotBar({ controlGroup: v }), [["", t("qpcr.studioPickControl")], ...groups.map((group) => [group, group] as const)])}
        {:else if draft.sigMode === "custom"}
          {#each pairs as pair, index (index)}
            <div class="grid grid-cols-1 items-end gap-2 lg:grid-cols-[minmax(0,0.9fr)_minmax(0,1fr)_minmax(0,1fr)_auto]">
              {@render selectField(t("qpcr.studioPairGene"), pair.gene || "ALL", (v) => setPairGene(index, v),
                [["ALL", t("qpcr.studioAllGenes")], ...sourceGenes.map((name) => [name, name] as const)])}
              {@render selectField(t("qpcr.controlGroup"), pair.control, (v) => editPair(index, "control", v), [["", "—"], ...pairGroups(pair.gene || "ALL").map((group) => [group, group] as const)])}
              {@render selectField(t("qpcr.studioTreatment"), pair.treatment, (v) => editPair(index, "treatment", v), [["", "—"], ...pairGroups(pair.gene || "ALL").filter((group) => group !== pair.control).map((group) => [group, group] as const)])}
              <button type="button" class="mynx-btn" aria-label={t("qpcr.studioRemovePair")} onclick={() => updatePlotBar({ customPairs: pairs.filter((_, i) => index !== i) })}>
                <IconX size={16} aria-hidden="true" />
              </button>
            </div>
          {/each}
          <button type="button" class="mynx-btn self-start" disabled={groups.length < 2} onclick={addPair}>
            <IconPlus size={16} aria-hidden="true" />{t("qpcr.studioAddPair")}
          </button>
        {/if}
        <details class="rounded-md border border-border">
          <summary class="cursor-pointer px-2 py-1.5 text-footnote font-medium">{t("qpcr.studioStatDetails")}</summary>
          <div class="flex flex-col gap-3 p-2 pt-0">
            <div class="grid grid-cols-2 gap-3">
              {@render selectField(t("qpcr.statTest"), draft.statTest, (v) => updatePlotBar({ statTest: v }), methods.map(([key, label]) => [key, t(label)]))}
              {@render selectField(t("qpcr.pAdjustMethod"), draft.pAdjustMethod, (v) => updatePlotBar({ pAdjustMethod: v }),
                [["holm", t("qpcr.studioHolm")], ["bonferroni", "Bonferroni"], ["BH", "BH (FDR)"], ["none", t("qpcr.studioNone")]])}
              <div class="grid grid-cols-[minmax(0,1fr)_auto] items-end gap-1">
                {@render selectField(t("qpcr.studioTestScale"), options.statScale,
                  (v) => update({ statScale: v as QpcrBarOptions["statScale"] }),
                  [["log2", t("qpcr.studioLog2Scale")], ["raw", t("qpcr.studioRawScale")]])}
                {@render help("testScale", t("qpcr.studioTestScaleHint"))}
              </div>
              <div class="grid grid-cols-[minmax(0,1fr)_auto] items-end gap-1">
                {@render selectField(t("qpcr.studioAdjustmentScope"), options.adjustmentScope,
                  (v) => update({ adjustmentScope: v as QpcrBarOptions["adjustmentScope"] }),
                  [["all-tests", t("qpcr.studioAllTests")], ["within-gene", t("qpcr.studioWithinGene")]])}
                {@render help("adjustScope", t("qpcr.studioAdjustmentScopeHint"))}
              </div>
              {@render selectField(t("qpcr.labelStyle"), draft.labelStyle, (v) => updatePlotBar({ labelStyle: v }),
                [["p.signif", t("qpcr.studioStars")], ["p", t("qpcr.studioPValue")], ["both", t("qpcr.studioBoth")]])}
              {@render numberField(t("qpcr.studioBracketBaseGap"), options.bracketGap, (v) => update({ bracketGap: v }), 0, 0.25, 0.005)}
              {@render numberField(t("qpcr.studioBracketDrop"), options.bracketHeight, (v) => update({ bracketHeight: v }), 0, 0.25, 0.005)}
              {@render numberField(t("qpcr.studioBracketStep"), draft.bracketStep, (v) => updatePlotBar({ bracketStep: v }), 0.01, 0.8, 0.01)}
              {@render numberField(t("qpcr.studioBracketLabelGap"), draft.bracketLabelGap, (v) => updatePlotBar({ bracketLabelGap: v }), 0, 0.8, 0.01)}
            </div>
            {@render switchField(t("qpcr.studioHideNs"), !draft.showNs, (v) => updatePlotBar({ showNs: !v }))}
          </div>
        </details>
      </fieldset>
    </div>
  </details>

  <details open>
    <summary class="cursor-pointer px-3 py-2 text-callout font-semibold">{t("qpcr.studioExport")}</summary>
    <div class="flex flex-col gap-3 px-3 pb-3">
      <div class="flex flex-wrap gap-2">
        {#each BAR_SIZES as [width, height], index (width)}
          <button type="button" class="mynx-btn aria-pressed:ring-1 aria-pressed:ring-accent" aria-pressed={!draft.autoSize && draft.width * MM_PER_INCH === width && draft.height * MM_PER_INCH === height}
            onclick={() => updatePlotBar({ width: width / MM_PER_INCH, height: height / MM_PER_INCH, autoSize: false })}>
            {t(sizeNames[index])} ({width} × {height} mm)
          </button>
        {/each}
      </div>
      <div class="grid grid-cols-2 gap-3 xl:grid-cols-4">
        {@render numberField(t("qpcr.studioWidth"), Number((draft.width * MM_PER_INCH).toFixed(2)),
          (v) => updatePlotBar({ width: v / MM_PER_INCH, autoSize: false }), 25, 508, 0.1)}
        {@render numberField(t("qpcr.studioHeight"), Number((draft.height * MM_PER_INCH).toFixed(2)),
          (v) => updatePlotBar({ height: v / MM_PER_INCH, autoSize: false }), 25, 508, 0.1)}
        {@render selectField("DPI", String(draft.dpi), (v) => updatePlotBar({ dpi: Number(v) }), [["300", "300"], ["600", "600"]])}
        {@render selectField(t("qpcr.plotFormat"), draft.format, (v) => updatePlotBar({ format: v }),
          [["png", "PNG"], ["pdf", t("qpcr.studioPdf")], ["svg", t("qpcr.studioSvg")], ["tiff", "TIFF"]])}
      </div>
      {@render switchField(t("qpcr.studioAutoDimensions"), draft.autoSize, (v) => updatePlotBar({ autoSize: v }))}
      {@render switchField(t("qpcr.studioZip"), options.zip, (v) => update({ zip: v }))}
    </div>
  </details>

  <details>
    <summary class="cursor-pointer px-3 py-2 text-callout font-semibold">{t("qpcr.studioAxes")}</summary>
    <div class="flex flex-col gap-3 px-3 pb-3">
      <div class="grid grid-cols-2 gap-3">
        {@render selectField(t("qpcr.scientificNotation"), options.yScientific, (v) => update({ yScientific: v }),
          [["auto", t("qpcr.studioAuto")], ["on", t("qpcr.studioOn")], ["off", t("qpcr.studioOff")]])}
        {@render selectField(t("qpcr.studioYLimit"), options.yMax === null ? "auto" : "manual",
          (v) => update({ yMax: v === "auto" ? null : geneRows.reduce((max, row) => Math.max(max, row.average + (row.stdev ?? 0)), 1e-12) || 1 }),
          [["auto", t("qpcr.studioHeadroom")], ["manual", t("qpcr.studioManual")]])}
        {#if options.yMax !== null}
          {@render numberField(t("qpcr.studioYMax"), options.yMax, (v) => update({ yMax: v }), Number.MIN_VALUE, Number.MAX_VALUE, 0.001)}
        {/if}
        {@render numberField(t("qpcr.studioTickLength"), draft.tickLength, (v) => updatePlotBar({ tickLength: v }), 0, 15)}
      </div>
      {@render switchField(t("qpcr.studioTickInward"), options.ticksInward, (v) => update({ ticksInward: v }))}
      {@render switchField(t("qpcr.studioGroupLabels"), draft.showXTick, (v) => updatePlotBar({ showXTick: v }))}
      {@render switchField(t("qpcr.studioWrapPlus"), draft.wrapPlus, (v) => updatePlotBar({ wrapPlus: v }))}
      <div class="flex flex-wrap items-center gap-2" role="group" aria-label={t("qpcr.studioAngle")}>
        <span class="text-footnote">{t("qpcr.studioAngle")}</span>
        {#each [0, 30, 45, 90] as angle (angle)}
          <button type="button" class="mynx-btn aria-pressed:ring-1 aria-pressed:ring-accent" aria-pressed={draft.xAngle === angle} onclick={() => updatePlotBar({ xAngle: angle })}>{angle}°</button>
        {/each}
      </div>
      {#if groups.length > 1}
        <span class="text-footnote font-medium">{t("qpcr.studioOrder")}</span>
        <ol class="flex flex-col gap-1" bind:this={list}>
          {#each groups as group, index (group)}
            <li class="grid min-w-0 grid-cols-[auto_minmax(0,1fr)_auto_auto] items-center gap-1 rounded-md border p-1 text-footnote {dropOn === group && dragFrom !== group ? 'border-accent' : 'border-border'}">
              <span class="touch-none cursor-grab select-none p-1" aria-hidden="true"
                onpointerdown={(event) => beginGroupDrag(event, group)}
                onpointermove={trackGroupDrag} onpointerup={endGroupDrag}
                onpointercancel={endGroupDrag} onlostpointercapture={endGroupDrag}>
                <IconGripVertical size={15} />
              </span>
              <span class="mynx-truncate" title={group}>{group}</span>
              <button type="button" class="mynx-btn" disabled={index === 0}
                aria-label={t("qpcr.studioMoveUp", { group })} onclick={() => void move(group, index - 1, "earlier")}>
                <IconArrowUp size={14} aria-hidden="true" />
              </button>
              <button type="button" class="mynx-btn" disabled={index === groups.length - 1}
                aria-label={t("qpcr.studioMoveDown", { group })} onclick={() => void move(group, index + 1, "later")}>
                <IconArrowDown size={14} aria-hidden="true" />
              </button>
            </li>
          {/each}
        </ol>
        <span class="sr-only" aria-live="polite">{announcement}</span>
      {/if}
    </div>
  </details>

  <details>
    <summary class="cursor-pointer px-3 py-2 text-callout font-semibold">{t("qpcr.studioTypography")}</summary>
    <div class="flex flex-col gap-3 px-3 pb-3">
      {@render textField(t("qpcr.studioTitle"), options.title ?? gene, (v) => update({ title: v }))}
      <button type="button" class="mynx-btn self-start" disabled={options.title === null} onclick={() => update({ title: null })}>{t("qpcr.studioUseGene")}</button>
      {@render switchField(t("qpcr.studioItalic"), options.titleItalic, (v) => update({ titleItalic: v }))}
      {@render textField(t("qpcr.xLabel"), draft.xLabel, (v) => updatePlotBar({ xLabel: v }))}
      {@render textField(t("qpcr.yLabel"), displayedYLabel, (v) => updatePlotBar({ yLabel: v }))}
      {#if !automaticYLabel}
        <button type="button" class="mynx-btn self-start" onclick={() => updatePlotBar({ yLabel: "Relative expression" })}>
          {t("qpcr.studioDefaultYLabel")}
        </button>
      {/if}
      {#if source?.reference}
        {@render switchField(t("qpcr.studioReferenceItalic"), options.referenceItalic,
          (v) => update({ referenceItalic: v }))}
      {/if}
      <div class="grid grid-cols-2 gap-3 xl:grid-cols-3">
        {@render numberField(t("qpcr.studioTitleSize"), draft.titleSize, (v) => updatePlotBar({ titleSize: v }), 1, 80)}
        {@render numberField(t("qpcr.studioTitleGap"), options.titleGap, (v) => update({ titleGap: v }), 0, 100)}
        {@render numberField(t("qpcr.studioYLabelSize"), draft.yLabelSize, (v) => updatePlotBar({ yLabelSize: v }), 1, 60)}
        {@render numberField(t("qpcr.studioYLabelGap"), options.yLabelGap, (v) => update({ yLabelGap: v }), 0, 60)}
        {@render numberField(t("qpcr.studioXLabelSize"), options.xLabelSize, (v) => update({ xLabelSize: v }), 1, 60)}
        {@render numberField(t("qpcr.studioXLabelGap"), options.xLabelGap, (v) => update({ xLabelGap: v }), 0, 60)}
        {@render numberField(t("qpcr.studioYTickSize"), draft.yTickSize, (v) => updatePlotBar({ yTickSize: v }), 1, 60)}
        {@render numberField(t("qpcr.studioYTickGap"), options.yTickGap, (v) => update({ yTickGap: v }), 0, 60)}
        {@render numberField(t("qpcr.studioXTickSize"), draft.xTickSize, (v) => updatePlotBar({ xTickSize: v }), 1, 60)}
        {@render numberField(t("qpcr.studioXTickGap"), options.xTickGap, (v) => update({ xTickGap: v }), 0, 60)}
        {@render numberField(t("qpcr.studioSigSize"), draft.bracketTextSize, (v) => updatePlotBar({ bracketTextSize: v }), 1, 60)}
      </div>
      <span class="text-footnote font-medium">{t("qpcr.studioMargins")}</span>
      <div class="grid grid-cols-2 gap-3 xl:grid-cols-4">
        {#each marginLabels as label, index (label)}
          {@render numberField(t(label), options.margins[index], (value) => {
            const margins: QpcrBarOptions["margins"] = [...options.margins];
            margins[index] = value;
            update({ margins });
          }, 0, 75)}
        {/each}
      </div>
    </div>
  </details>

  <details>
    <summary class="cursor-pointer px-3 py-2 text-callout font-semibold">{t("qpcr.studioStyle")}</summary>
    <div class="flex flex-col gap-3 px-3 pb-3">
      <div class="flex flex-wrap items-center gap-2">
        {@render colorField(t("qpcr.barFill"), draft.barFill, (v) => updatePlotBar({ barFill: v }))}
        {#each BAR_COLORS as color (color)}
          <button type="button" class="mynx-btn aria-pressed:ring-1 aria-pressed:ring-accent" aria-label={color} aria-pressed={draft.barFill.toLowerCase() === color.toLowerCase()}
            onclick={() => updatePlotBar({ barFill: color })}>
            <span class="size-4 rounded-sm border border-border" style:background-color={color} aria-hidden="true"></span>
          </button>
        {/each}
      </div>
      {@render switchField(t("qpcr.studioOutline"), options.barOutline, (v) => update({ barOutline: v }))}
      {@render switchField(t("qpcr.studioAutoBars"), draft.barWidth === 0, (v) => updatePlotBar({ barWidth: v ? 0 : 0.6 }))}
      <div class="grid grid-cols-2 gap-3 xl:grid-cols-3">
        {#if options.barOutline}
          {@render colorField(t("qpcr.barBorder"), draft.barBorder, (v) => updatePlotBar({ barBorder: v }))}
          {@render numberField(t("qpcr.studioOutlineWidth"), draft.barBorderWidth, (v) => updatePlotBar({ barBorderWidth: v }), 0, 4)}
        {/if}
        {#if draft.barWidth > 0}
          {@render numberField(t("qpcr.studioBarWidth"), draft.barWidth, (v) => updatePlotBar({ barWidth: v }), 0.3, 0.9, 0.01)}
        {/if}
        {@render selectField(t("qpcr.studioErrorType"), options.errorType, (v) => update({ errorType: v }),
          [["sd", t("qpcr.studioSd")], ["sem", t("qpcr.studioSem")], ["none", t("qpcr.studioNone")]])}
        {#if options.errorType !== "none"}
          {@render colorField(t("qpcr.errorColor"), draft.errorColor, (v) => updatePlotBar({ errorColor: v }))}
          {@render numberField(t("qpcr.studioErrorWidth"), draft.errorWidth, (v) => updatePlotBar({ errorWidth: v }), 0.05, 4, 0.05)}
          {@render numberField(t("qpcr.studioCapWidth"), options.errorCapWidth, (v) => update({ errorCapWidth: v }), 0.05, 4, 0.05)}
          {@render numberField(t("qpcr.studioCapRatio"), draft.errorCap, (v) => updatePlotBar({ errorCap: v }), 0, 0.9, 0.01)}
        {/if}
        {@render numberField(t("qpcr.studioXAxisWidth"), options.axisXWidth, (v) => update({ axisXWidth: v }), 0.05, 4, 0.05)}
        {@render numberField(t("qpcr.studioYAxisWidth"), options.axisYWidth, (v) => update({ axisYWidth: v }), 0.05, 4, 0.05)}
        {@render numberField(t("qpcr.studioTickWidth"), options.tickWidth, (v) => update({ tickWidth: v }), 0.05, 4, 0.05)}
        {@render numberField(t("qpcr.studioBracketWidth"), draft.bracketWidth, (v) => updatePlotBar({ bracketWidth: v }), 0.05, 4, 0.05)}
      </div>
    </div>
  </details>
</div>

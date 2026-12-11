<script lang="ts">
  import { Tabs } from "bits-ui";
  import IconBook from "@tabler/icons-svelte/icons/book";
  import IconListDetails from "@tabler/icons-svelte/icons/list-details";
  import IconRoute from "@tabler/icons-svelte/icons/route";
  import IconTool from "@tabler/icons-svelte/icons/tool";
  import IconFileSpreadsheet from "@tabler/icons-svelte/icons/file-spreadsheet";
  import IconFileText from "@tabler/icons-svelte/icons/file-text";
  import RnaSeqHelpModes from "../features/rnaseq/RnaSeqHelpModes.svelte";
  import IconChartBar from "@tabler/icons-svelte/icons/chart-bar";
  import IconChartHistogram from "@tabler/icons-svelte/icons/chart-histogram";
  import IconDna2 from "@tabler/icons-svelte/icons/dna-2";
  import IconHome from "@tabler/icons-svelte/icons/home";
  import IconMessageChatbot from "@tabler/icons-svelte/icons/message-chatbot";
  import IconPhoto from "@tabler/icons-svelte/icons/photo";
  import IconSettingsCog from "@tabler/icons-svelte/icons/settings-cog";
  import IconDownload from "@tabler/icons-svelte/icons/download";
  import { save as saveDialog } from "@tauri-apps/plugin-dialog";
  import { app } from "../app/state.svelte";
  import { t } from "../app/i18n.svelte";
  import { pushToast } from "../app/state.svelte";
  import CopyableText from "./CopyableText.svelte";
  import { qpcrAnalysisTemplate } from "../features/qpcr/analysis-template.js";
  import { workerCreateImportTemplate, writeFileBytes } from "../features/qpcr/client.js";
  import { routeTitleKey } from "../lib/router.svelte";
  import Modal from "./Modal.svelte";

  type ManualKey = "home" | "chat" | "image" | "qpcr" | "rnaseq" | "charts" | "settings";

  const pageIcons = {
    home: IconHome,
    chat: IconMessageChatbot,
    image: IconPhoto,
    qpcr: IconChartBar,
    rnaseq: IconDna2,
    charts: IconChartHistogram,
    settings: IconSettingsCog,
  };

  const toolName = $derived(t(routeTitleKey(app.route)));

  const key = $derived.by((): ManualKey => {
    switch (app.route) {
      case "/chat":
        return "chat";
      case "/image":
        return "image";
      case "/qpcr":
        return "qpcr";
      case "/rnaseq":
        return "rnaseq";
      case "/charts":
        return "charts";
      case "/settings":
        return "settings";
      default:
        return "home";
    }
  });

  const PageIcon = $derived(pageIcons[key]);
  const title = $derived(t("help.manual.title", { tool: toolName }));
  const intro = $derived(t(`help.${key}.body`));
  const principle = $derived(lines(t(`help.${key}.principle`)));
  const prepare = $derived(lines(t(`help.${key}.prepare`)));
  const flow = $derived(lines(t(`help.${key}.flow`)));
  const paths = $derived(flow.map(splitEntry));
  const steps = $derived(lines(t(`help.${key}.steps`)).map(splitEntry));
  const controls = $derived(lines(t(`help.${key}.buttons`)).map(splitEntry));
  const results = $derived(lines(t(`help.${key}.results`)));
  const troubleshooting = $derived(lines(t(`help.${key}.troubleshooting`)).map(splitEntry));
  const guideTabs = [
    { id: "workflow", label: "help.manual.workflowTab", Icon: IconBook },
    { id: "modes", label: "help.rnaseq.modesTab", Icon: IconRoute, tool: "rnaseq" },
    { id: "reference", label: "help.manual.referenceTab", Icon: IconListDetails },
    { id: "troubleshooting", label: "help.manual.troubleshootingTab", Icon: IconTool },
    { id: "templates", label: "help.manual.templatesTab", Icon: IconFileSpreadsheet, tool: "qpcr" },
  ] as const;
  let layoutWidth = $state(0);
  const orientation = $derived(layoutWidth >= 688 ? "vertical" : "horizontal");

  const qpcrTemplate = $derived(qpcrAnalysisTemplate(app.language));
  const qpcrExampleRows = [
    ["ReferenceGene", "Control", "20.3"],
    ["TargetGene", "Control", "25.1"],
    ["ReferenceGene", "Treatment", "20.1"],
    ["TargetGene", "Treatment", "22.4"],
  ];

  function lines(value: string): string[] {
    return value.split("\n").map((line) => line.trim()).filter(Boolean);
  }

  function splitEntry(entry: string): { title: string; detail: string } {
    const separator = entry.search(/[：:]/);
    if (separator < 0) return { title: entry, detail: "" };
    return { title: entry.slice(0, separator).trim(), detail: entry.slice(separator + 1).trim() };
  }

  async function downloadQpcrTemplate(): Promise<void> {
    try {
      const path = await saveDialog({
        defaultPath: app.language === "zh" ? "qPCR实验分析记录模板.md" : "qPCR-analysis-record-template.md",
        filters: [{ name: "Markdown", extensions: ["md"] }],
      });
      if (!path) return;
      await writeFileBytes(path, new TextEncoder().encode(qpcrTemplate).buffer);
      pushToast("success", t("qpcr.templateDownloaded"));
    } catch (err) {
      const detail = err instanceof Error ? err.message : String(err);
      pushToast("error", detail);
    }
  }

  async function downloadQpcrImportTemplate(): Promise<void> {
    try {
      const path = await saveDialog({
        defaultPath: app.language === "zh" ? "qPCR原始数据导入模板.xlsx" : "qPCR-raw-data-import-template.xlsx",
        filters: [
          {
            name: app.language === "zh" ? "Excel 工作簿" : "Excel Workbook",
            extensions: ["xlsx"],
          },
        ],
      });
      if (!path) return;
      const { bytes } = await workerCreateImportTemplate();
      await writeFileBytes(path, bytes);
      pushToast("success", t("qpcr.importTemplateDownloaded"));
    } catch (err) {
      const detail = err instanceof Error ? err.message : String(err);
      pushToast("error", detail);
    }
  }
</script>

{#snippet prose(value: string)}
  {#each value.split(/`([^`]+)`/g) as part, index (index)}
    {#if index % 2 === 1}
      <code class="help-code">{part}</code>
    {:else}{part}{/if}
  {/each}
{/snippet}

{#snippet noteList(items: string[])}
  <ul class="help-notes grid gap-2.5 text-body leading-relaxed text-text-secondary">
    {#each items as item, index (index)}
      <li>{@render prose(item)}</li>
    {/each}
  </ul>
{/snippet}

<Modal bind:open={app.helpOpen} {title} description={intro} width={960} panelClass="mynx-help-panel">
  {#snippet titleIcon()}
    <span class="grid size-9 shrink-0 place-items-center rounded-(--mynx-radius-control) bg-selected text-accent">
      <PageIcon size={19} stroke={1.75} aria-hidden="true" />
    </span>
  {/snippet}

  <div class="help-layout min-h-0 flex-1" bind:clientWidth={layoutWidth}>
    {#key key}
      <Tabs.Root value="workflow" {orientation} class="mynx-help-tabs">
        <Tabs.List aria-label={title} class="mynx-help-sections">
          {#each guideTabs as tab (tab.id)}
            {#if !("tool" in tab) || tab.tool === key}
              <Tabs.Trigger value={tab.id} class="mynx-help-section">
                <tab.Icon size={17} stroke={1.7} aria-hidden="true" />
                {t(tab.label)}
              </Tabs.Trigger>
            {/if}
          {/each}
        </Tabs.List>

        <Tabs.Content value="workflow" class="mynx-help-chapter">
          <article class="help-reading">
            <section class="help-overview">
              <h2 class="text-headline font-semibold">{t("help.manual.flow")}</h2>
              {#if key === "qpcr"}
                <dl class="mt-2 divide-y divide-separator">
                  {#each paths as path (path.title)}
                    <div class="help-definition-row">
                      <dt class="text-callout font-semibold">{path.title}</dt>
                      <dd class="text-body leading-relaxed text-text-secondary">{@render prose(path.detail)}</dd>
                    </div>
                  {/each}
                </dl>
              {:else}
                <ol class="help-flow" style:--help-flow-count={flow.length}>
                  {#each flow as stage, index (index)}
                    <li class="help-flow-step">
                      <span class="help-flow-marker mynx-num" aria-hidden="true">{index + 1}</span>
                      <span class="text-callout font-semibold leading-snug">{stage}</span>
                    </li>
                  {/each}
                </ol>
              {/if}
            </section>

            <section class="flex flex-col gap-2.5">
              <h2 class="text-headline font-semibold">{t("help.manual.prepare")}</h2>
              {@render noteList(prepare)}
            </section>

            <section>
              <h2 class="text-headline font-semibold">{t("help.manual.steps")}</h2>
              <ol class="mt-2 divide-y divide-separator">
                {#each steps as step, index (index)}
                  <li class="help-step py-3">
                    <span class="help-step-marker mynx-num" aria-hidden="true">{index + 1}</span>
                    <div class="min-w-0">
                      <h3 class="text-body font-semibold">{@render prose(step.title)}</h3>
                      {#if step.detail}
                        <p class="mt-1 text-body leading-relaxed text-text-secondary">{@render prose(step.detail)}</p>
                      {/if}
                    </div>
                  </li>
                {/each}
              </ol>
            </section>

            <section class="flex flex-col gap-2.5 border-t border-separator pt-4">
              <h2 class="text-headline font-semibold">{t("help.manual.principle")}</h2>
              {@render noteList(principle)}
            </section>
          </article>
        </Tabs.Content>

        {#if key === "rnaseq"}
          <Tabs.Content value="modes" class="mynx-help-chapter">
            <article class="help-reading">
              <RnaSeqHelpModes />
            </article>
          </Tabs.Content>
        {/if}

        <Tabs.Content value="reference" class="mynx-help-chapter">
          <article class="help-reading">
            <section class="flex flex-col gap-3">
              <h2 class="text-headline font-semibold">{t("help.manual.buttons")}</h2>
              <dl class="mynx-help-controls divide-y divide-separator rounded-(--mynx-radius-control) border border-separator">
                {#each controls as control, index (index)}
                  <div class="help-definition-row px-3">
                    <dt class="min-w-0 text-callout font-semibold leading-relaxed">
                      {@render prose(control.detail ? control.title : t("help.manual.other"))}
                    </dt>
                    <dd class="min-w-0 text-body leading-relaxed text-text-secondary">
                      {@render prose(control.detail || control.title)}
                    </dd>
                  </div>
                {/each}
              </dl>
            </section>

            <section class="flex flex-col gap-2.5">
              <h2 class="text-headline font-semibold">{t("help.manual.results")}</h2>
              {@render noteList(results)}
            </section>
          </article>
        </Tabs.Content>

        <Tabs.Content value="troubleshooting" class="mynx-help-chapter">
          <article class="help-reading">
            <section>
              <h2 class="text-headline font-semibold">{t("help.manual.troubleshooting")}</h2>
              <dl class="mt-2 divide-y divide-separator">
                {#each troubleshooting as issue, index (index)}
                  <div class="py-3">
                    <dt class="text-body font-semibold">{@render prose(issue.title)}</dt>
                    {#if issue.detail}
                      <dd class="mt-1 text-body leading-relaxed text-text-secondary">{@render prose(issue.detail)}</dd>
                    {/if}
                  </div>
                {/each}
              </dl>
            </section>
          </article>
        </Tabs.Content>

        {#if key === "qpcr"}
          <Tabs.Content value="templates" class="mynx-help-chapter">
            <article class="help-reading">
              <section class="flex flex-col gap-3">
                <div class="help-template-heading">
                  <IconFileSpreadsheet size={22} stroke={1.6} class="text-accent" aria-hidden="true" />
                  <div class="min-w-0">
                    <h2 class="text-headline font-semibold">{t("qpcr.importTemplateTitle")}</h2>
                    <p class="mt-1 text-body leading-relaxed text-text-secondary">{t("qpcr.importTemplateHint")}</p>
                  </div>
                </div>
                <button type="button" class="mynx-btn self-start" onclick={() => void downloadQpcrImportTemplate()}>
                  <IconDownload size={16} stroke={1.7} aria-hidden="true" />
                  {t("qpcr.downloadImportTemplate")}
                </button>
                <div class="mynx-help-table rounded-(--mynx-radius-control) border border-separator">
                  <table class="w-full border-collapse text-left text-callout">
                    <caption class="sr-only">{t("qpcr.importTemplateTitle")}</caption>
                    <thead class="bg-surface-2 text-text-secondary">
                      <tr>
                        <th scope="col">Target</th>
                        <th scope="col">Sample</th>
                        <th scope="col">Cq</th>
                      </tr>
                    </thead>
                    <tbody class="divide-y divide-separator">
                      {#each qpcrExampleRows as row (row[0] + row[1])}
                        <tr>
                          {#each row as cell, index (index)}
                            <td class:mynx-num={index === 2}>{cell}</td>
                          {/each}
                        </tr>
                      {/each}
                    </tbody>
                  </table>
                </div>
              </section>

              <section class="flex flex-col gap-3 border-t border-separator pt-5">
                <div class="help-template-heading">
                  <IconFileText size={22} stroke={1.6} class="text-accent" aria-hidden="true" />
                  <div class="min-w-0">
                    <h2 class="text-headline font-semibold">{t("qpcr.templateTitle")}</h2>
                    <p class="mt-1 text-body leading-relaxed text-text-secondary">{t("qpcr.templateHint")}</p>
                  </div>
                </div>
                <div class="flex flex-wrap items-center gap-2">
                  <CopyableText text={qpcrTemplate} label={t("qpcr.copyTemplate")} copyLabel={t("qpcr.copyTemplate")} />
                  <button type="button" class="mynx-btn" onclick={() => void downloadQpcrTemplate()}>
                    <IconDownload size={16} stroke={1.7} aria-hidden="true" />
                    {t("qpcr.downloadTemplate")}
                  </button>
                </div>
                <pre class="max-h-56 overflow-y-auto whitespace-pre-wrap rounded-(--mynx-radius-control) border border-separator bg-surface-2 p-3 text-footnote leading-relaxed text-text-secondary">{qpcrTemplate}</pre>
              </section>
            </article>
          </Tabs.Content>
        {/if}
      </Tabs.Root>
    {/key}
  </div>
</Modal>

<style>
  .help-layout {
    container: help-layout / inline-size;
  }

  .help-layout :global(.mynx-help-tabs) {
    display: grid;
    block-size: 100%;
    grid-template-rows: auto minmax(0, 1fr);
    grid-template-columns: minmax(0, 1fr);
    border-block-start: 1px solid var(--color-separator);
  }

  .help-layout :global(.mynx-help-sections) {
    display: flex;
    gap: 0.25rem;
    min-inline-size: 0;
    flex-wrap: wrap;
    padding-inline: 0.75rem;
    border-block-end: 1px solid var(--color-separator);
    background: var(--color-surface-2);
  }

  .help-layout :global(.mynx-help-section) {
    display: flex;
    flex: none;
    align-items: center;
    gap: 0.5rem;
    min-block-size: 2.75rem;
    max-inline-size: 100%;
    padding-inline: 0.625rem;
    border-block-end: 2px solid transparent;
    color: var(--color-text-secondary);
    font-size: var(--text-callout);
    font-weight: 600;
    text-align: start;
    overflow-wrap: anywhere;
  }

  .help-layout :global(.mynx-help-section:hover) {
    background: var(--color-hover);
    color: var(--color-text);
  }

  .help-layout :global(.mynx-help-section[aria-selected="true"]) {
    border-color: var(--color-accent);
    color: var(--color-accent);
  }

  .help-layout :global(.mynx-help-section > svg) {
    flex: none;
  }

  .help-layout :global(.mynx-help-section:focus-visible),
  .help-layout :global(.mynx-help-chapter:focus-visible) {
    outline-offset: -3px;
  }

  .help-layout :global(.mynx-help-chapter) {
    grid-row: 2;
    min-block-size: 0;
    min-inline-size: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    container: help-chapter / inline-size;
  }

  .help-layout :global(.mynx-help-tabs[data-orientation="vertical"]) {
    grid-template-columns: 10.75rem minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr);
  }

  .help-layout :global([data-orientation="vertical"] > .mynx-help-sections) {
    flex-direction: column;
    padding: 0.875rem 0.625rem;
    border-block-end: 0;
    border-inline-end: 1px solid var(--color-separator);
    overflow-y: auto;
  }

  .help-layout :global([data-orientation="vertical"] .mynx-help-section) {
    min-block-size: 2.5rem;
    border-block-end: 0;
    border-inline-start: 2px solid transparent;
    border-radius: var(--mynx-radius-control);
    white-space: normal;
  }

  .help-layout :global([data-orientation="vertical"] .mynx-help-section[aria-selected="true"]) {
    border-inline-start-color: var(--color-accent);
    background: var(--color-selected);
  }

  .help-layout :global([data-orientation="vertical"] > .mynx-help-chapter) {
    grid-area: 1 / 2;
  }

  .help-reading {
    display: flex;
    flex-direction: column;
    gap: 1.5rem;
    max-inline-size: 52rem;
    margin-inline: auto;
    padding: 1.125rem clamp(1rem, 4cqi, 2rem) 1.5rem;
    overflow-wrap: anywhere;
  }

  .help-overview {
    padding: 0.875rem 1rem;
    border: 1px solid var(--color-separator);
    border-radius: var(--mynx-radius-control);
    background: var(--color-surface-2);
  }

  .help-flow {
    display: grid;
    margin-block-start: 0.875rem;
  }

  .help-flow-step,
  .help-step,
  .help-template-heading {
    display: grid;
    grid-template-columns: 1.75rem minmax(0, 1fr);
    align-items: start;
    gap: 0.625rem;
  }

  .help-flow-step {
    position: relative;
    align-items: center;
    padding-block-end: 0.75rem;
  }

  .help-flow-step:last-child {
    padding-block-end: 0;
  }

  .help-flow-step:not(:last-child)::after {
    position: absolute;
    inset-block: 1.75rem 0;
    inset-inline-start: calc(0.875rem - 0.5px);
    inline-size: 1px;
    background: var(--color-separator);
    content: "";
  }

  .help-flow-marker,
  .help-step-marker {
    display: grid;
    inline-size: 1.75rem;
    block-size: 1.75rem;
    place-items: center;
    border-radius: 50%;
    background: var(--color-selected);
    color: var(--color-accent);
    font-size: var(--text-footnote);
    font-weight: 600;
  }

  .help-flow-marker {
    border: 1px solid var(--color-accent);
  }

  .help-notes {
    list-style: disc;
    padding-inline-start: 1.125rem;
  }

  .help-notes > li::marker {
    color: var(--color-accent);
  }

  .help-code {
    border-radius: var(--mynx-radius-control);
    background: var(--color-fill);
    padding-inline: 0.25em;
    color: var(--color-text);
    font-family: var(--font-mono);
    font-size: var(--text-footnote);
  }

  .help-definition-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.25rem 1rem;
    padding-block: 0.625rem;
  }

  .mynx-help-table :is(th, td) {
    padding: 0.5rem 0.75rem;
  }

  @container help-layout (inline-size < 27rem) {
    .help-layout :global(.mynx-help-section > svg) {
      display: none;
    }
  }

  @container help-chapter (inline-size >= 34rem) {
    .help-flow {
      grid-template-columns: repeat(var(--help-flow-count), minmax(0, 1fr));
    }

    .help-flow-step {
      display: flex;
      flex-direction: column;
      gap: 0.5rem;
      padding: 0 0.375rem;
      text-align: center;
    }

    .help-flow-step:not(:last-child)::after {
      inset-block: 0.875rem auto;
      inset-inline: calc(50% + 0.875rem) calc(-50% + 0.875rem);
      inline-size: auto;
      block-size: 1px;
    }

    .help-definition-row {
      grid-template-columns: minmax(7.5rem, 0.4fr) minmax(0, 1fr);
    }
  }
</style>

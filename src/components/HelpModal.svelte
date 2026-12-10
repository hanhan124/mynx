<script lang="ts">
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
  const intro = $derived(t(`help.${key}.body`));
  const principle = $derived(t(`help.${key}.principle`).split("\n").filter((s) => s.trim()));
  const prepare = $derived(t(`help.${key}.prepare`).split("\n").filter((s) => s.trim()));
  const flow = $derived(t(`help.${key}.flow`).split("\n").filter((s) => s.trim()));
  const steps = $derived.by(() =>
    t(`help.${key}.steps`)
      .split("\n")
      .filter((s) => s.trim())
      .map((entry) => {
        const separator = entry.search(/[：:]/);
        return separator < 0
          ? { title: entry, detail: "" }
          : {
              title: entry.slice(0, separator).trim(),
              detail: entry.slice(separator + 1).trim(),
            };
      }),
  );
  const controls = $derived.by(() =>
    t(`help.${key}.buttons`)
      .split("\n")
      .filter((s) => s.trim())
      .map((entry) => {
        const separator = entry.search(/[：:]/);
        return separator < 0
          ? { name: t("help.manual.other"), detail: entry }
          : {
              name: entry.slice(0, separator).trim(),
              detail: entry.slice(separator + 1).trim(),
            };
      }),
  );
  const results = $derived(t(`help.${key}.results`).split("\n").filter((s) => s.trim()));
  const troubleshooting = $derived(
    t(`help.${key}.troubleshooting`).split("\n").filter((s) => s.trim()),
  );
  const qpcrTemplate = $derived(qpcrAnalysisTemplate(app.language));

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

<Modal bind:open={app.helpOpen} title={t("help.label")} description={intro} width={key === "rnaseq" ? 860 : 760}>
  <article class="help-layout mynx-help flex min-w-0 flex-col gap-5">
    <div class="flex min-w-0 items-center gap-2.5">
      <span class="mynx-help-icon flex h-9 w-9 shrink-0 items-center justify-center rounded-md border border-border bg-surface-2 text-accent">
        <PageIcon size={18} stroke={1.7} aria-hidden="true" />
      </span>
      <h2 class="min-w-0 text-headline font-semibold">{toolName}</h2>
    </div>

    <section class="flex flex-col gap-1.5">
      <h3 class="text-body font-semibold text-text">{t("help.manual.flow")}</h3>
      <ol class="help-flow" aria-label={t("help.manual.flow")}>
        {#each flow as stage, i (i)}
          <li class="help-flow-step">
            <span class="help-flow-marker" aria-hidden="true">{i + 1}</span>
            <span class="help-flow-label">{stage}</span>
          </li>
        {/each}
      </ol>
    </section>

    <div class="help-two-col min-w-0">
      <section class="min-w-0 border-s-2 border-accent/35 ps-3">
        <h3 class="mb-2 text-body font-semibold text-text">{t("help.manual.principle")}</h3>
        <ul class="flex flex-col gap-2">
          {#each principle as item, i (i)}
            <li class="text-body leading-relaxed text-text-secondary">{item}</li>
          {/each}
        </ul>
      </section>

      <section class="min-w-0 border-s-2 border-border ps-3">
        <h3 class="mb-2 text-body font-semibold text-text">{t("help.manual.prepare")}</h3>
        <ul class="flex flex-col gap-2">
          {#each prepare as item, i (i)}
            <li class="text-body leading-relaxed text-text-secondary">{item}</li>
          {/each}
        </ul>
      </section>
    </div>

    <section class="flex flex-col gap-1.5">
      <h3 class="text-body font-semibold text-text">{t("help.manual.steps")}</h3>
      <ol class="flex flex-col divide-y divide-border">
        {#each steps as step, i (i)}
          <li class="flex min-w-0 gap-3 py-2.5 first:pt-1 last:pb-1">
            <span
              class="inline-flex h-6 w-6 shrink-0 items-center justify-center rounded-full bg-accent/10 text-callout font-semibold text-accent"
            >{i + 1}</span>
            <div class="min-w-0 flex-1">
              <p class="text-body font-medium leading-relaxed text-text">{step.title}</p>
              {#if step.detail}
                <p class="mt-0.5 text-body leading-relaxed text-text-secondary">{step.detail}</p>
              {/if}
            </div>
          </li>
        {/each}
      </ol>
    </section>

    <section class="flex flex-col gap-1.5">
      <h3 class="text-body font-semibold text-text">{t("help.manual.buttons")}</h3>
      <dl class="mynx-help-controls divide-y divide-border rounded-md border border-border">
        {#each controls as control, i (i)}
          <div class="help-control-row min-w-0 px-3 py-2.5">
            <dt class="min-w-0 text-callout font-semibold leading-relaxed text-text">{control.name}</dt>
            <dd class="min-w-0 text-body leading-relaxed text-text-secondary">{control.detail}</dd>
          </div>
        {/each}
      </dl>
    </section>

    <div class="help-two-col min-w-0">
      <section class="min-w-0 flex flex-col gap-1.5">
        <h3 class="text-body font-semibold text-text">{t("help.manual.results")}</h3>
        <ul class="flex flex-col gap-2">
          {#each results as item, i (i)}
            <li class="text-body leading-relaxed text-text-secondary">{item}</li>
          {/each}
        </ul>
      </section>

      <section class="min-w-0 flex flex-col gap-1.5">
        <h3 class="text-body font-semibold text-text">{t("help.manual.troubleshooting")}</h3>
        <ul class="flex flex-col gap-2">
          {#each troubleshooting as item, i (i)}
            <li class="text-body leading-relaxed text-text-secondary">{item}</li>
          {/each}
        </ul>
      </section>
    </div>

    {#if key === "rnaseq"}
      <section class="flex min-w-0 flex-col gap-3 border-t border-border pt-4">
        <div>
          <h3 class="text-body font-semibold text-text">{t("help.rnaseq.regimesTitle")}</h3>
          <p class="mt-1 text-callout leading-relaxed text-text-secondary">
            {t("help.rnaseq.regimesIntro")}
          </p>
        </div>

        <!-- 3-Regime Comparison Matrix -->
        <div class="mynx-help-table max-w-full overflow-auto rounded-md border border-border">
          <table class="w-full min-w-[600px] border-separate border-spacing-0 text-left text-footnote">
            <caption class="sr-only">{t("help.rnaseq.regimesTitle")}</caption>
            <thead class="bg-surface-2 text-text-secondary">
              <tr>
                <th scope="col" class="border-b border-r border-border px-2.5 py-2 font-semibold">{t("help.rnaseq.tblRegime")}</th>
                <th scope="col" class="border-b border-r border-border px-2.5 py-2 font-semibold">{t("help.rnaseq.tblCondition")}</th>
                <th scope="col" class="border-b border-r border-border px-2.5 py-2 font-semibold">{t("help.rnaseq.tblEngine")}</th>
                <th scope="col" class="border-b border-r border-border px-2.5 py-2 font-semibold">{t("help.rnaseq.tblUiParams")}</th>
                <th scope="col" class="border-b border-border px-2.5 py-2 font-semibold">{t("help.rnaseq.tblPlots")}</th>
              </tr>
            </thead>
            <tbody class="align-top text-text-secondary">
              <tr>
                <td class="border-b border-r border-border px-2.5 py-2 font-semibold text-success">{t("help.rnaseq.regRepName")}</td>
                <td class="border-b border-r border-border px-2.5 py-2">{t("help.rnaseq.regRepCond")}</td>
                <td class="border-b border-r border-border px-2.5 py-2">{t("help.rnaseq.regRepEngine")}</td>
                <td class="border-b border-r border-border px-2.5 py-2">{t("help.rnaseq.regRepParams")}</td>
                <td class="border-b border-border px-2.5 py-2">{t("help.rnaseq.regRepPlots")}</td>
              </tr>
              <tr>
                <td class="border-b border-r border-border px-2.5 py-2 font-semibold text-warning">{t("help.rnaseq.regNoRepName")}</td>
                <td class="border-b border-r border-border px-2.5 py-2">{t("help.rnaseq.regNoRepCond")}</td>
                <td class="border-b border-r border-border px-2.5 py-2">{t("help.rnaseq.regNoRepEngine")}</td>
                <td class="border-b border-r border-border px-2.5 py-2">{t("help.rnaseq.regNoRepParams")}</td>
                <td class="border-b border-border px-2.5 py-2">{t("help.rnaseq.regNoRepPlots")}</td>
              </tr>
              <tr>
                <td class="border-r border-border px-2.5 py-2 font-semibold text-accent">{t("help.rnaseq.regMixName")}</td>
                <td class="border-r border-border px-2.5 py-2">{t("help.rnaseq.regMixCond")}</td>
                <td class="border-r border-border px-2.5 py-2">{t("help.rnaseq.regMixEngine")}</td>
                <td class="border-r border-border px-2.5 py-2">{t("help.rnaseq.regMixParams")}</td>
                <td class="px-2.5 py-2">{t("help.rnaseq.regMixPlots")}</td>
              </tr>
            </tbody>
          </table>
        </div>

        <!-- Flowchart 1: Pure Multi-Replicate -->
        <div class="rnaseq-flow-card rnaseq-flow-rep rounded-lg border border-border bg-surface-2/40 p-3">
          <div class="mb-2.5 flex flex-wrap items-center gap-2">
            <span class="mynx-badge mynx-badge-success">{t("help.rnaseq.flowRepBadge")}</span>
            <h4 class="text-callout font-semibold text-text">{t("help.rnaseq.flowRepTitle")}</h4>
          </div>
          <div class="rnaseq-fc">
            <div class="rnaseq-fc-node">
              <span class="rnaseq-fc-step">1</span>
              <div class="rnaseq-fc-body">
                <div class="rnaseq-fc-title">{t("help.rnaseq.flowRepS1Title")}</div>
                <div class="rnaseq-fc-desc">{t("help.rnaseq.flowRepS1Desc")}</div>
              </div>
            </div>
            <div class="rnaseq-fc-arrow" aria-hidden="true">↓</div>
            <div class="rnaseq-fc-node">
              <span class="rnaseq-fc-step">2</span>
              <div class="rnaseq-fc-body">
                <div class="rnaseq-fc-title">{t("help.rnaseq.flowRepS2Title")}</div>
                <div class="rnaseq-fc-desc">{t("help.rnaseq.flowRepS2Desc")}</div>
              </div>
            </div>
            <div class="rnaseq-fc-arrow" aria-hidden="true">↓</div>
            <div class="rnaseq-fc-split">
              <div class="rnaseq-fc-branch">
                <div class="rnaseq-fc-branch-tag text-accent">Option A · DESeq2</div>
                <div class="rnaseq-fc-desc">{t("help.rnaseq.flowRepBranchA")}</div>
              </div>
              <div class="rnaseq-fc-branch">
                <div class="rnaseq-fc-branch-tag text-accent">Option B · edgeR QLF</div>
                <div class="rnaseq-fc-desc">{t("help.rnaseq.flowRepBranchB")}</div>
              </div>
            </div>
            <div class="rnaseq-fc-arrow" aria-hidden="true">↓</div>
            <div class="rnaseq-fc-node">
              <span class="rnaseq-fc-step">4</span>
              <div class="rnaseq-fc-body">
                <div class="rnaseq-fc-title">{t("help.rnaseq.flowRepS4Title")}</div>
                <div class="rnaseq-fc-desc">{t("help.rnaseq.flowRepS4Desc")}</div>
              </div>
            </div>
            <div class="rnaseq-fc-arrow" aria-hidden="true">↓</div>
            <div class="rnaseq-fc-node rnaseq-fc-node-accent">
              <span class="rnaseq-fc-step">5</span>
              <div class="rnaseq-fc-body">
                <div class="rnaseq-fc-title">{t("help.rnaseq.flowRepS5Title")}</div>
                <div class="rnaseq-fc-desc">{t("help.rnaseq.flowRepS5Desc")}</div>
              </div>
            </div>
          </div>
        </div>

        <!-- Flowchart 2: Pure Single-Replicate -->
        <div class="rnaseq-flow-card rnaseq-flow-norep rounded-lg border border-border bg-surface-2/40 p-3">
          <div class="mb-2.5 flex flex-wrap items-center gap-2">
            <span class="mynx-badge mynx-badge-queued">{t("help.rnaseq.flowNoRepBadge")}</span>
            <h4 class="text-callout font-semibold text-text">{t("help.rnaseq.flowNoRepTitle")}</h4>
          </div>
          <div class="rnaseq-fc">
            <div class="rnaseq-fc-node">
              <span class="rnaseq-fc-step">1</span>
              <div class="rnaseq-fc-body">
                <div class="rnaseq-fc-title">{t("help.rnaseq.flowNoRepS1Title")}</div>
                <div class="rnaseq-fc-desc">{t("help.rnaseq.flowNoRepS1Desc")}</div>
              </div>
            </div>
            <div class="rnaseq-fc-arrow" aria-hidden="true">↓</div>
            <div class="rnaseq-fc-node">
              <span class="rnaseq-fc-step">2</span>
              <div class="rnaseq-fc-body">
                <div class="rnaseq-fc-title">{t("help.rnaseq.flowNoRepS2Title")}</div>
                <div class="rnaseq-fc-desc">{t("help.rnaseq.flowNoRepS2Desc")}</div>
              </div>
            </div>
            <div class="rnaseq-fc-arrow" aria-hidden="true">↓</div>
            <div class="rnaseq-fc-node rnaseq-fc-node-warn">
              <span class="rnaseq-fc-step">3</span>
              <div class="rnaseq-fc-body">
                <div class="rnaseq-fc-title">{t("help.rnaseq.flowNoRepS3Title")}</div>
                <div class="rnaseq-fc-desc">{t("help.rnaseq.flowNoRepS3Desc")}</div>
              </div>
            </div>
            <div class="rnaseq-fc-arrow" aria-hidden="true">↓</div>
            <div class="rnaseq-fc-node">
              <span class="rnaseq-fc-step">4</span>
              <div class="rnaseq-fc-body">
                <div class="rnaseq-fc-title">{t("help.rnaseq.flowNoRepS4Title")}</div>
                <div class="rnaseq-fc-desc">{t("help.rnaseq.flowNoRepS4Desc")}</div>
              </div>
            </div>
            <div class="rnaseq-fc-arrow" aria-hidden="true">↓</div>
            <div class="rnaseq-fc-node">
              <span class="rnaseq-fc-step">5</span>
              <div class="rnaseq-fc-body">
                <div class="rnaseq-fc-title">{t("help.rnaseq.flowNoRepS5Title")}</div>
                <div class="rnaseq-fc-desc">{t("help.rnaseq.flowNoRepS5Desc")}</div>
              </div>
            </div>
          </div>
        </div>

        <!-- Flowchart 3: Mixed Replicate + Single-Replicate -->
        <div class="rnaseq-flow-card rnaseq-flow-mixed rounded-lg border border-border bg-surface-2/40 p-3">
          <div class="mb-2.5 flex flex-wrap items-center gap-2">
            <span class="mynx-badge mynx-badge-running">{t("help.rnaseq.flowMixBadge")}</span>
            <h4 class="text-callout font-semibold text-text">{t("help.rnaseq.flowMixTitle")}</h4>
          </div>
          <div class="rnaseq-fc">
            <div class="rnaseq-fc-node">
              <span class="rnaseq-fc-step">1</span>
              <div class="rnaseq-fc-body">
                <div class="rnaseq-fc-title">{t("help.rnaseq.flowMixS1Title")}</div>
                <div class="rnaseq-fc-desc">{t("help.rnaseq.flowMixS1Desc")}</div>
              </div>
            </div>
            <div class="rnaseq-fc-arrow" aria-hidden="true">↓</div>
            <div class="rnaseq-fc-node rnaseq-fc-node-accent">
              <span class="rnaseq-fc-step">2</span>
              <div class="rnaseq-fc-body">
                <div class="rnaseq-fc-title">{t("help.rnaseq.flowMixS2Title")}</div>
                <div class="rnaseq-fc-desc">{t("help.rnaseq.flowMixS2Desc")}</div>
              </div>
            </div>
            <div class="rnaseq-fc-arrow" aria-hidden="true">↓</div>
            <div class="rnaseq-fc-split">
              <div class="rnaseq-fc-branch rnaseq-fc-branch-rep">
                <div class="rnaseq-fc-branch-tag text-success">{t("help.rnaseq.flowMixLeftTag")}</div>
                <div class="rnaseq-fc-desc">{t("help.rnaseq.flowMixLeftDesc")}</div>
              </div>
              <div class="rnaseq-fc-branch rnaseq-fc-branch-norep">
                <div class="rnaseq-fc-branch-tag text-warning">{t("help.rnaseq.flowMixRightTag")}</div>
                <div class="rnaseq-fc-desc">{t("help.rnaseq.flowMixRightDesc")}</div>
              </div>
            </div>
            <div class="rnaseq-fc-arrow" aria-hidden="true">↓</div>
            <div class="rnaseq-fc-node">
              <span class="rnaseq-fc-step">4</span>
              <div class="rnaseq-fc-body">
                <div class="rnaseq-fc-title">{t("help.rnaseq.flowMixS4Title")}</div>
                <div class="rnaseq-fc-desc">{t("help.rnaseq.flowMixS4Desc")}</div>
              </div>
            </div>
            <div class="rnaseq-fc-arrow" aria-hidden="true">↓</div>
            <div class="rnaseq-fc-node">
              <span class="rnaseq-fc-step">5</span>
              <div class="rnaseq-fc-body">
                <div class="rnaseq-fc-title">{t("help.rnaseq.flowMixS5Title")}</div>
                <div class="rnaseq-fc-desc">{t("help.rnaseq.flowMixS5Desc")}</div>
              </div>
            </div>
          </div>
        </div>
      </section>
    {/if}

    {#if key === "qpcr"}
      <section class="flex min-w-0 flex-col gap-2 border-t border-border pt-4">
        <div>
          <h3 class="text-body font-semibold text-text">{t("qpcr.importTemplateTitle")}</h3>
          <p class="mt-1 text-callout leading-relaxed text-text-secondary">{t("qpcr.importTemplateHint")}</p>
        </div>
        <div class="mynx-help-table max-w-full overflow-auto rounded-md border border-border">
          <table class="w-full min-w-[360px] border-separate border-spacing-0 text-left text-callout">
            <caption class="sr-only">{t("qpcr.importTemplateTitle")}</caption>
            <thead class="bg-surface-2 text-text-secondary">
              <tr>
                <th scope="col" class="border-b border-r border-border px-3 py-2">Target</th>
                <th scope="col" class="border-b border-r border-border px-3 py-2">Sample</th>
                <th scope="col" class="border-b border-border px-3 py-2">Cq</th>
              </tr>
            </thead>
            <tbody>
              <tr><td class="border-b border-r border-border px-3 py-2">ReferenceGene</td><td class="border-b border-r border-border px-3 py-2">Control</td><td class="border-b border-border px-3 py-2">20.3</td></tr>
              <tr><td class="border-b border-r border-border px-3 py-2">TargetGene</td><td class="border-b border-r border-border px-3 py-2">Control</td><td class="border-b border-border px-3 py-2">25.1</td></tr>
              <tr><td class="border-b border-r border-border px-3 py-2">ReferenceGene</td><td class="border-b border-r border-border px-3 py-2">Treatment</td><td class="border-b border-border px-3 py-2">20.1</td></tr>
              <tr><td class="border-r border-border px-3 py-2">TargetGene</td><td class="border-r border-border px-3 py-2">Treatment</td><td class="px-3 py-2">22.4</td></tr>
            </tbody>
          </table>
        </div>
        <button type="button" class="mynx-btn self-start" onclick={() => void downloadQpcrImportTemplate()}>
          <IconDownload size={15} stroke={1.7} aria-hidden="true" />
          {t("qpcr.downloadImportTemplate")}
        </button>
      </section>

      <section class="flex min-w-0 flex-col gap-2 border-t border-border pt-4">
        <div>
          <h3 class="text-body font-semibold text-text">{t("qpcr.templateTitle")}</h3>
          <p class="mt-1 text-callout leading-relaxed text-text-secondary">{t("qpcr.templateHint")}</p>
        </div>
        <div class="flex flex-wrap items-center gap-2">
          <CopyableText text={qpcrTemplate} label={t("qpcr.copyTemplate")} copyLabel={t("qpcr.copyTemplate")} />
          <button type="button" class="mynx-btn" onclick={() => void downloadQpcrTemplate()}>
            <IconDownload size={15} stroke={1.7} aria-hidden="true" />
            {t("qpcr.downloadTemplate")}
          </button>
        </div>
        <pre class="mynx-help-pre max-h-64 overflow-auto whitespace-pre-wrap rounded-md border border-border bg-surface-2 p-3 text-footnote leading-relaxed text-text-secondary">{qpcrTemplate}</pre>
      </section>
    {/if}
  </article>
</Modal>

<style>
  .help-layout {
    container: help / inline-size;
  }

  .help-flow {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0;
  }

  .help-flow-step {
    position: relative;
    display: grid;
    grid-template-columns: 2rem minmax(0, 1fr);
    align-items: start;
    gap: 0.75rem;
    min-width: 0;
    padding-block: 0.375rem 1rem;
  }

  .help-flow-step:not(:last-child)::before {
    position: absolute;
    inset-block: 2.375rem 0;
    inset-inline-start: 0.9375rem;
    width: 1px;
    background: var(--color-border);
    content: "";
  }

  .help-flow-marker {
    position: relative;
    z-index: 1;
    display: grid;
    width: 2rem;
    height: 2rem;
    place-items: center;
    border: 1px solid var(--color-accent);
    border-radius: 9999px;
    background: var(--color-surface);
    color: var(--color-accent);
    font-size: 12px;
    font-weight: 600;
    line-height: 1;
  }

  .help-flow-label {
    min-width: 0;
    padding-block-start: 0.375rem;
    color: var(--color-text);
    font-size: 13px;
    font-weight: 500;
    line-height: 1.5;
  }

  .help-two-col {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 1rem;
  }

  .help-control-row {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.375rem;
  }

  @container help (inline-size >= 40rem) {
    .help-flow {
      grid-template-columns: repeat(4, minmax(0, 1fr));
    }

    .help-flow-step {
      display: flex;
      flex-direction: column;
      align-items: center;
      gap: 0.625rem;
      padding: 0 0.375rem;
      text-align: center;
    }

    .help-flow-step:not(:last-child)::before {
      inset-block-start: 1rem;
      inset-block-end: auto;
      inset-inline-start: calc(50% + 1rem);
      inset-inline-end: calc(-50% + 1rem);
      width: auto;
      height: 1px;
    }

    .help-flow-label {
      padding-block-start: 0;
    }

    .help-two-col {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }

    .help-control-row {
      grid-template-columns: minmax(0, 0.34fr) minmax(0, 1fr);
      gap: 1rem;
    }
  }
  :global(html[data-ui-style]) .help-flow-marker {
    border: 0;
    background: var(--color-accent);
    color: var(--color-on-accent);
    box-shadow: 0 1px 2px color-mix(in srgb, var(--color-accent) 30%, transparent);
  }

  :global(html[data-ui-style]) .help-flow-step:not(:last-child)::before {
    background: var(--color-separator);
  }

  .rnaseq-fc {
    display: flex;
    flex-direction: column;
    gap: 0.35rem;
  }

  .rnaseq-fc-node {
    display: flex;
    align-items: flex-start;
    gap: 0.625rem;
    padding: 0.5rem 0.65rem;
    border-radius: 0.5rem;
    border: 1px solid var(--color-border);
    background: var(--color-surface);
  }

  .rnaseq-fc-node-accent {
    border-color: color-mix(in srgb, var(--color-accent) 45%, var(--color-border));
    background: color-mix(in srgb, var(--color-accent) 6%, var(--color-surface));
  }

  .rnaseq-fc-node-warn {
    border-color: color-mix(in srgb, var(--color-warning) 45%, var(--color-border));
    background: color-mix(in srgb, var(--color-warning) 7%, var(--color-surface));
  }

  .rnaseq-fc-step {
    display: inline-grid;
    place-items: center;
    width: 1.35rem;
    height: 1.35rem;
    flex-shrink: 0;
    border-radius: 9999px;
    background: var(--color-surface-2);
    border: 1px solid var(--color-border);
    color: var(--color-text);
    font-size: 11px;
    font-weight: 600;
    margin-top: 0.08rem;
  }

  .rnaseq-fc-body {
    min-width: 0;
    flex: 1;
  }

  .rnaseq-fc-title {
    font-size: 12.5px;
    font-weight: 600;
    color: var(--color-text);
    line-height: 1.4;
  }

  .rnaseq-fc-desc {
    margin-top: 0.15rem;
    font-size: 12px;
    color: var(--color-text-secondary);
    line-height: 1.5;
  }

  .rnaseq-fc-arrow {
    align-self: center;
    color: var(--color-text-secondary);
    font-size: 12px;
    line-height: 1;
    user-select: none;
  }

  .rnaseq-fc-split {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0.5rem;
  }

  @container help (inline-size >= 36rem) {
    .rnaseq-fc-split {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }

  .rnaseq-fc-branch {
    padding: 0.55rem 0.65rem;
    border-radius: 0.5rem;
    border: 1px dashed var(--color-border);
    background: var(--color-surface);
  }

  .rnaseq-fc-branch-rep {
    border-color: color-mix(in srgb, var(--color-success) 55%, var(--color-border));
    background: color-mix(in srgb, var(--color-success) 6%, var(--color-surface));
  }

  .rnaseq-fc-branch-norep {
    border-color: color-mix(in srgb, var(--color-warning) 55%, var(--color-border));
    background: color-mix(in srgb, var(--color-warning) 6%, var(--color-surface));
  }

  .rnaseq-fc-branch-tag {
    font-size: 12px;
    font-weight: 600;
    line-height: 1.35;
  }
</style>

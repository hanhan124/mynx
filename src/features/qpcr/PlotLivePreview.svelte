<script module lang="ts">
  let pending: Promise<void> = Promise.resolve();
  let activeToken = 0;
</script>

<script lang="ts">
  import { onDestroy } from "svelte";
  import { app } from "../../app/state.svelte.js";
  import { localizeErrorMessage, t } from "../../app/i18n.svelte.js";
  import type { QpcrPlotRunConfig } from "../../lib/contracts/generated/qpcr/QpcrPlotRunConfig.js";
  import { qpcrPlotRun } from "./client.js";
  import { cancelPlot } from "./state.svelte.js";

  let { config, blocked, busy = $bindable(false) }: {
    config: QpcrPlotRunConfig;
    blocked: boolean;
    busy?: boolean;
  } = $props();

  let image = $state.raw<{
    src: string;
    expression: QpcrPlotRunConfig["expression"];
    gene: QpcrPlotRunConfig["previewGene"];
    kind: string;
  } | null>(null);
  const currentImage = $derived(image?.expression === config.expression &&
    image?.gene === config.previewGene && image?.kind === config.kind ? image.src : "");
  let error = $state("");
  let lastConfig: QpcrPlotRunConfig | null = null;
  let stopped = $state(false);
  let revision = $state(0);
  let lastRevision = -1;
  let rendering = $state(false);
  let disposed = false;

  onDestroy(() => {
    disposed = true;
    if (rendering) {
      busy = false;
      void cancelPlot();
    }
  });

  $effect(() => {
    const request = config;
    const attempt = revision;
    if (blocked || rendering || (lastConfig === request && lastRevision === attempt)) return;
    const timer = setTimeout(() => {
      if (disposed) return;
      const token = ++activeToken;
      lastConfig = request;
      lastRevision = attempt;
      stopped = false;
      error = "";
      busy = true;
      rendering = true;
      pending = pending.catch(() => undefined).then(async () => {
        if (disposed || token !== activeToken) {
          if (!disposed) {
            busy = false;
            rendering = false;
          }
          return;
        }
        try {
          const result = await qpcrPlotRun(request, () => {});
          if (disposed || token !== activeToken) return;
          if (result.cancelled) stopped = true;
          else if (!result.ok) error = localizeErrorMessage(result.error ?? t("qpcr.plotFailed"), app.language);
          else if (result.preview) image = {
            src: result.preview, expression: request.expression, gene: request.previewGene, kind: request.kind,
          };
        } catch (reason) {
          if (disposed || token !== activeToken) return;
          error = localizeErrorMessage(reason instanceof Error ? reason.message : String(reason), app.language);
        } finally {
          if (!disposed && token === activeToken) {
            busy = false;
            rendering = false;
          }
        }
      });
    }, 325);
    return () => {
      clearTimeout(timer);
    };
  });
</script>

<section class="rounded-lg border border-border bg-surface-2 p-3" aria-label={t("qpcr.studioLive")}>
  <div class="flex flex-wrap items-center justify-between gap-2">
    <h2 class="text-callout font-semibold">{t("qpcr.studioLive")}</h2>
    {#if rendering}
      <button type="button" class="mynx-btn" onclick={() => void cancelPlot()}>{t("qpcr.plotCancel")}</button>
    {:else if error || stopped}
      <button type="button" class="mynx-btn" disabled={blocked} onclick={() => revision++}>{t("qpcr.studioRetry")}</button>
    {/if}
  </div>
  <div class="mt-2 grid min-h-24 place-items-center" aria-busy={rendering}>
    {#if currentImage}
      <img class="max-h-[min(30rem,42vh)] max-w-full rounded-md object-contain" src={currentImage} alt={config.previewGene || t("qpcr.studioLive")} />
    {/if}
    {#if rendering}
      <p class="text-footnote text-text-secondary" role="status">{t("qpcr.plotRunning")}</p>
    {:else if error}
      <p class="max-w-full whitespace-pre-wrap break-words text-footnote text-danger" role="alert">{error}</p>
    {:else if stopped}
      <p class="text-footnote text-text-secondary" role="status">{t("status.cancelled")}</p>
    {/if}
  </div>
</section>

<script lang="ts">
  import { Tabs } from "bits-ui";
  import IconGitBranch from "@tabler/icons-svelte/icons/git-branch";
  import { t } from "../../app/i18n.svelte";

  const modes = [
    {
      id: "replicate",
      label: "regRep",
      flow: "flowRep",
      badge: "mynx-badge-success",
      branches: [
        { title: "DESeq2", description: "flowRepBranchA" },
        { title: "edgeR QLF", description: "flowRepBranchB" },
      ],
    },
    {
      id: "noreplicate",
      label: "regNoRep",
      flow: "flowNoRep",
      badge: "mynx-badge-queued",
      branches: [],
    },
    {
      id: "mixed",
      label: "regMix",
      flow: "flowMix",
      badge: "mynx-badge-running",
      branches: [
        { titleKey: "flowMixLeftTag", description: "flowMixLeftDesc" },
        { titleKey: "flowMixRightTag", description: "flowMixRightDesc" },
      ],
    },
  ] as const;

  const facts = [
    { suffix: "Engine", label: "tblEngine" },
    { suffix: "Params", label: "tblUiParams" },
    { suffix: "Plots", label: "tblPlots" },
  ] as const;

  const steps = [1, 2, 3, 4, 5];
</script>

<section class="mode-guide min-w-0 space-y-4 [overflow-wrap:anywhere]">
  <div class="flex items-start gap-3">
    <span class="grid size-9 shrink-0 place-items-center rounded-(--mynx-radius-control) bg-selected text-accent">
      <IconGitBranch size={18} stroke={1.7} aria-hidden="true" />
    </span>
    <div class="min-w-0">
      <h2 class="text-headline font-semibold text-text">{t("help.rnaseq.regimesTitle")}</h2>
      <p class="mt-1 max-w-prose text-body leading-relaxed text-text-secondary">
        {t("help.rnaseq.regimesIntro")}
      </p>
    </div>
  </div>

  <Tabs.Root value="replicate">
    <Tabs.List
      aria-label={t("help.rnaseq.modesTab")}
      class="flex max-w-full gap-1 overflow-x-auto rounded-(--mynx-radius-control) border border-border bg-surface-2/60 p-1"
    >
      {#each modes as mode (mode.id)}
        <Tabs.Trigger
          value={mode.id}
          class="min-h-8 flex-1 basis-auto shrink-0 whitespace-nowrap rounded-(--mynx-radius-control) border border-transparent px-2 text-callout font-semibold text-text-secondary hover:bg-hover aria-selected:border-accent aria-selected:bg-selected aria-selected:text-accent"
        >
          {t(`help.rnaseq.${mode.label}Name`)}
        </Tabs.Trigger>
      {/each}
    </Tabs.List>

    {#each modes as mode (mode.id)}
      <Tabs.Content value={mode.id}>
        <div class="flex min-w-0 flex-col gap-5 pt-3">
          <dl class="mode-facts rounded-(--mynx-radius-control) border border-border bg-surface-2/55">
            <div class="mode-condition">
              <dt class="text-callout font-semibold text-text">{t("help.rnaseq.tblCondition")}</dt>
              <dd class="mt-1 text-body leading-relaxed text-text">{t(`help.rnaseq.${mode.label}Cond`)}</dd>
            </div>
            {#each facts as fact (fact.suffix)}
              <div class="mode-fact">
                <dt class="text-callout font-semibold text-text">{t(`help.rnaseq.${fact.label}`)}</dt>
                <dd class="text-body leading-relaxed text-text-secondary">
                  {t(`help.rnaseq.${mode.label}${fact.suffix}`)}
                </dd>
              </div>
            {/each}
          </dl>

          <section>
            <div class="mb-4 flex flex-wrap items-center gap-2">
              <span class="mynx-badge {mode.badge}">{t(`help.rnaseq.${mode.flow}Badge`)}</span>
              <h3 class="text-body font-semibold text-text">{t(`help.rnaseq.${mode.flow}Title`)}</h3>
            </div>
            <ol class="mode-timeline">
              {#each steps as step (step)}
                <li>
                  <span class="mode-step-number mynx-num" aria-hidden="true">{step}</span>
                  <div class="min-w-0">
                    {#if step === 3 && mode.branches.length}
                      <h4 class="text-callout font-semibold text-text">{t("help.rnaseq.tblEngine")}</h4>
                      <div class="mode-branches mt-2 grid gap-2">
                        {#each mode.branches as branch (branch.description)}
                          <div class="min-w-0 rounded-(--mynx-radius-control) border border-border bg-surface-2/60 px-3 py-2">
                            <p class="text-callout font-semibold text-accent">
                              {"titleKey" in branch ? t(`help.rnaseq.${branch.titleKey}`) : branch.title}
                            </p>
                            <p class="mt-1 text-body leading-relaxed text-text-secondary">
                              {t(`help.rnaseq.${branch.description}`)}
                            </p>
                          </div>
                        {/each}
                      </div>
                    {:else}
                      <h4 class="text-callout font-semibold text-text">{t(`help.rnaseq.${mode.flow}S${step}Title`)}</h4>
                      <p class="mt-1 text-body leading-relaxed text-text-secondary">
                        {t(`help.rnaseq.${mode.flow}S${step}Desc`)}
                      </p>
                    {/if}
                  </div>
                </li>
              {/each}
            </ol>
          </section>
        </div>
      </Tabs.Content>
    {/each}
  </Tabs.Root>
</section>

<style>
  .mode-guide {
    container: rna-help-modes / inline-size;
  }

  .mode-condition,
  .mode-fact {
    padding: 0.625rem 0.875rem;
  }

  .mode-condition {
    border-radius: var(--mynx-radius-control) var(--mynx-radius-control) 0 0;
    background: var(--color-selected);
  }

  .mode-fact {
    display: grid;
    gap: 0.25rem 1rem;
    border-block-start: 1px solid var(--color-separator);
  }

  .mode-timeline > li {
    position: relative;
    display: grid;
    grid-template-columns: 1.75rem minmax(0, 1fr);
    gap: 0.75rem;
    padding-block-end: 1rem;
  }

  .mode-timeline > li:not(:last-child)::before {
    position: absolute;
    inset-block: 1.75rem 0;
    inset-inline-start: calc(0.875rem - 0.5px);
    inline-size: 1px;
    background: var(--color-separator);
    content: "";
  }

  .mode-step-number {
    display: grid;
    block-size: 1.75rem;
    place-items: center;
    border: 1px solid var(--color-border);
    border-radius: 50%;
    background: var(--color-surface);
    color: var(--color-accent);
    font-size: var(--text-footnote);
    font-weight: 600;
  }

  @container rna-help-modes (inline-size >= 34rem) {
    .mode-fact {
      grid-template-columns: minmax(8rem, 0.35fr) minmax(0, 1fr);
    }

    .mode-branches {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
</style>

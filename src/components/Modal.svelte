<script lang="ts">
  import { Dialog } from "bits-ui";
  import type { Snippet } from "svelte";
  import IconX from "@tabler/icons-svelte/icons/x";
  import { t } from "../app/i18n.svelte";

  let {
    open = $bindable(false),
    title,
    titleIcon,
    description,
    children,
    width = 440,
    panelClass = "",
  }: {
    open?: boolean;
    title: string;
    titleIcon?: Snippet;
    description?: string;
    children?: Snippet;
    width?: number;
    panelClass?: string;
  } = $props();
</script>

<Dialog.Root bind:open>
    <Dialog.Portal>
        <Dialog.Overlay class="mynx-modal-scrim fixed inset-0 z-40 bg-(--mynx-scrim)" />
        <Dialog.Content
          class="mynx-card mynx-modal-panel fixed left-1/2 top-1/2 z-50 flex max-h-[85vh] -translate-x-1/2 -translate-y-1/2 flex-col overflow-hidden {panelClass}"
          style="width: min({width}px, calc(100vw - 32px))"
        >
          <div class="mynx-modal-heading flex items-center justify-between gap-2 px-5 pt-4">
            <Dialog.Title class="mynx-modal-title flex min-w-0 items-center gap-3 text-headline font-semibold text-text">
              {@render titleIcon?.()}
              {title}
            </Dialog.Title>
            <Dialog.Close
              class="mynx-btn mynx-modal-close h-7 w-7 p-0"
              aria-label={t("common.close")}
              title={t("common.close")}
            >
              <IconX size={15} stroke={1.6} />
            </Dialog.Close>
          </div>
          {#if description}
            <Dialog.Description class="mynx-modal-description px-5 pt-1 text-body text-text-secondary">
              {description}
            </Dialog.Description>
          {:else}
            <Dialog.Description class="sr-only">{title}</Dialog.Description>
          {/if}
          <div class="mynx-modal-body min-h-0 flex-1 overflow-y-auto px-5 pb-5 pt-3">
            {@render children?.()}
          </div>
        </Dialog.Content>
    </Dialog.Portal>
</Dialog.Root>

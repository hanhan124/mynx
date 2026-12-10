<script lang="ts">
  import IconExclamationCircle from "@tabler/icons-svelte/icons/exclamation-circle";

  interface Props {
    /** Plain-language explanation shown on hover or keyboard focus. */
    text: string;
    /** Optional accessible label; defaults to the tooltip text. */
    label?: string;
    /** Icon pixel size (defaults to 13). */
    size?: number;
  }

  let { text, label, size = 13 }: Props = $props();

  let triggerEl: HTMLButtonElement | null = $state(null);
  let open = $state(false);
  let tipX = $state(0);
  let tipY = $state(0);
  let placeBelow = $state(false);

  const MAX_WIDTH = 272;
  const VIEWPORT_PAD = 12;

  function computePosition(): void {
    if (!triggerEl) return;
    const rect = triggerEl.getBoundingClientRect();
    const centerX = rect.left + rect.width / 2;
    const half = MAX_WIDTH / 2;
    const vw = window.innerWidth;
    tipX = Math.max(VIEWPORT_PAD + half, Math.min(vw - VIEWPORT_PAD - half, centerX));
    placeBelow = rect.top < 110;
    tipY = placeBelow ? rect.bottom + 7 : rect.top - 7;
  }

  function show(): void {
    if (!text) return;
    computePosition();
    open = true;
  }

  function hide(): void {
    open = false;
  }

  $effect(() => {
    if (!open) return;
    const onScroll = () => {
      open = false;
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") open = false;
    };
    window.addEventListener("scroll", onScroll, { capture: true, passive: true });
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("scroll", onScroll, { capture: true });
      window.removeEventListener("keydown", onKey);
    };
  });

  function portalToBody(node: HTMLElement): { destroy(): void } {
    document.body.appendChild(node);
    return {
      destroy() {
        node.remove();
      },
    };
  }
</script>

<button
  bind:this={triggerEl}
  type="button"
  data-no-drag
  class="inline-flex shrink-0 items-center justify-center rounded-full text-text-tertiary transition-colors hover:text-accent focus-visible:text-accent"
  aria-label={label ?? text}
  onmouseenter={show}
  onmouseleave={hide}
  onfocus={show}
  onblur={hide}
  onclick={(e) => {
    e.preventDefault();
    e.stopPropagation();
    if (open) hide();
    else show();
  }}
>
  <IconExclamationCircle {size} stroke={1.75} aria-hidden="true" />
</button>

{#if open && text}
  <div
    use:portalToBody
    role="tooltip"
    class="pointer-events-none fixed z-50 max-w-[272px] rounded-xl border border-border bg-elevated/95 px-2.5 py-2 text-footnote leading-relaxed text-text shadow-lg backdrop-blur"
    style={`left: ${tipX}px; top: ${tipY}px; transform: translate(-50%, ${placeBelow ? "0%" : "-100%"});`}
  >
    {text}
  </div>
{/if}

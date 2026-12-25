<script lang="ts">
  export interface SelectOption {
    value: string;
    label: string;
    fontFamily?: string;
  }

  interface Props {
    id: string;
    label: string;
    value: string;
    options: readonly SelectOption[];
    onChange: (value: string) => void;
  }

  let { id, label, value, options, onChange }: Props = $props();

  let open = $state(false);
  let containerEl = $state<HTMLElement | null>(null);

  const selectedOption = $derived(options.find((opt) => opt.value === value) ?? options[0]);

  function selectValue(next: string): void {
    open = false;
    if (next !== value) {
      onChange(next);
    }
  }

  function handleTriggerKeydown(event: KeyboardEvent): void {
    if (event.key === 'Escape' && open) {
      event.stopPropagation();
      event.preventDefault();
      open = false;
    } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      if (!open) {
        open = true;
        return;
      }
      const idx = options.findIndex((o) => o.value === value);
      if (idx === -1) return;
      const step = event.key === 'ArrowDown' ? 1 : -1;
      const nextOpt = options[(idx + step + options.length) % options.length];
      if (nextOpt) {
        onChange(nextOpt.value);
      }
    }
  }

  $effect(() => {
    if (!open) return;

    const handlePointerDown = (event: PointerEvent): void => {
      const target = event.target as Node | null;
      if (containerEl && target && !containerEl.contains(target)) {
        open = false;
      }
    };

    const handleKeydown = (event: KeyboardEvent): void => {
      if (event.key === 'Escape') {
        event.stopPropagation();
        event.preventDefault();
        open = false;
      }
    };

    window.addEventListener('pointerdown', handlePointerDown, { capture: true });
    window.addEventListener('keydown', handleKeydown, { capture: true });
    return () => {
      window.removeEventListener('pointerdown', handlePointerDown, { capture: true });
      window.removeEventListener('keydown', handleKeydown, { capture: true });
    };
  });
</script>

<div bind:this={containerEl} class="relative flex items-center justify-between gap-3">
  <label for={id} class="text-xs font-medium" style="color: var(--text-secondary);">
    {label}
  </label>

  <div class="relative w-44 shrink-0">
    <button
      {id}
      type="button"
      class={[
        'btn-glass flex h-8.5 w-full cursor-pointer items-center justify-between gap-2 rounded-xl px-3 text-left text-xs font-medium',
        open && 'is-active',
      ]}
      style={selectedOption?.fontFamily ? `font-family: ${selectedOption.fontFamily};` : undefined}
      aria-haspopup="listbox"
      aria-expanded={open}
      onclick={() => (open = !open)}
      onkeydown={handleTriggerKeydown}
    >
      <span class="truncate" style="color: var(--text-primary);">
        {selectedOption?.label ?? value}
      </span>
      <svg
        viewBox="0 0 24 24"
        class={[
          'h-3.5 w-3.5 shrink-0 stroke-current transition-transform duration-200',
          open && 'rotate-180',
        ]}
        stroke-width="2"
        fill="none"
        aria-hidden="true"
      >
        <path d="m6 9 6 6 6-6" stroke-linecap="round" stroke-linejoin="round" />
      </svg>
    </button>

    {#if open}
      <ul
        role="listbox"
        aria-labelledby={id}
        class="glass-scroll absolute right-0 top-full z-50 m-0 mt-1.5 flex max-h-56 w-full list-none flex-col gap-0.5 overflow-y-auto rounded-xl p-1"
        style="background: var(--surface-bar); border: 1px solid var(--border-glass-strong); box-shadow: var(--shadow-card);"
      >
        {#each options as opt (opt.value)}
          <li role="none">
            <button
              type="button"
              role="option"
              aria-selected={opt.value === value}
              class={[
                'btn-ghost flex w-full cursor-pointer items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-xs font-medium',
                opt.value === value && 'is-active',
              ]}
              style={opt.fontFamily ? `font-family: ${opt.fontFamily};` : undefined}
              onclick={() => selectValue(opt.value)}
            >
              <span class="truncate">{opt.label}</span>
              {#if opt.value === value}
                <svg
                  viewBox="0 0 24 24"
                  class="h-3.5 w-3.5 shrink-0 stroke-current"
                  style="color: var(--accent);"
                  stroke-width="2.4"
                  fill="none"
                  aria-hidden="true"
                >
                  <path d="M5 13l4 4L19 7" stroke-linecap="round" stroke-linejoin="round" />
                </svg>
              {/if}
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</div>

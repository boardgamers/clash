<script lang="ts">
  import { Check, Wheat, Trees, Mountain, Lightbulb, Coins, Smile, Drama, Link, TriangleAlert } from 'lucide-svelte';
  import { resources, resourceNames, type Pile, type Resource } from './types';
  import { samePayment, paymentWithAmount } from './payment-options';
  import { pileText } from './model';
  import { rewardStorageWaste } from './reward-storage';
  import { currentLocale, translateText } from './localization';
  import ResourceAmount from './ResourceAmount.svelte';
  import ResourceText from './ResourceText.svelte';
  let {
    options,
    value,
    onChange,
    onPay,
    pending = false,
    optional = false,
    reward = false,
    variableAmount = false,
    label = 'Payment',
    minimal = false,
    stock,
    storageLimit,
  }: {
    options: { payment: Pile; disabled?: boolean }[];
    value: Pile;
    onChange: (payment: Pile) => void;
    onPay?: (payment: Pile) => void;
    pending?: boolean;
    optional?: boolean;
    reward?: boolean;
    variableAmount?: boolean;
    label?: string;
    minimal?: boolean;
    stock?: Pile;
    storageLimit?: Pile;
  } = $props();
  const icons = {
    food: Wheat,
    wood: Trees,
    ore: Mountain,
    ideas: Lightbulb,
    gold: Coins,
    mood_tokens: Smile,
    culture_tokens: Drama,
    captives: Link,
  };
  const empty = (payment: Pile) => !Object.values(payment).some(Boolean);
  const available = $derived(options.filter((option) => !option.disabled));
  const paid = $derived(available.filter((option) => !empty(option.payment)));
  const selected = $derived(
    available.find((option) => samePayment(option.payment, value)) ??
      available[0],
  );
  const allocation = $derived(selected?.payment);
  const waste = $derived(reward && allocation ? rewardStorageWaste(allocation, stock, storageLimit) : {});
  const hasWaste = $derived(Object.values(waste).some(Boolean));
  const emptyOption = $derived(options.find((option) => empty(option.payment)));
  const fields = $derived(
    resources
      .map((resource) => ({
        resource,
        amounts: [...new Set(paid.map((option) => option.payment[resource] ?? 0))].sort((a, b) => a - b),
      }))
      .filter((field) => field.amounts.some(Boolean)),
  );
  const fixed = $derived(
    Object.fromEntries(
      fields.filter((field) => field.amounts.length === 1).map((field) => [field.resource, field.amounts[0]]),
    ) as Pile,
  );
  const long = $derived(options.some((option) => Object.values(option.payment).filter(Boolean).length > 3));
  const costOnly = $derived(
    !!onPay &&
      optional &&
      !reward &&
      options.length <= 4 &&
      options.every((option) => Object.values(option.payment).filter(Boolean).length <= 1),
  );
  const emptyLabel = $derived(optional ? (costOnly ? 'No' : 'Decline') : onPay ? 'Continue' : 'Free');
  const verb = $derived(reward ? 'Gain' : 'Pay');
  function optionLabel(payment: Pile) {
    return empty(payment) ? emptyLabel : `${verb} ${pileText(payment)}`;
  }
  function wasteLabel(waste: Pile, locale: string) {
    return translateText(`${pileText(waste)} will be lost to the storage limit`, locale);
  }
  function choose(payment: Pile) {
    onChange(payment);
  }
  function setAmount(resource: Resource, amount: number) {
    if (selected)
      choose(
        paymentWithAmount(
          paid.map((option) => option.payment),
          selected.payment,
          resource,
          amount,
          reward ? 'food' : 'gold',
          !reward && !variableAmount,
        ),
      );
  }
  $effect(() => {
    if (selected && !samePayment(selected.payment, value)) onChange(selected.payment);
  });
</script>

{#if options.length <= 4}
  <div
    class="payment-choices compact-payments"
    class:single={options.length === 1}
    class:long-payments={long}
    class:cost-only={costOnly}
    role="group"
    aria-label={label}
  >
    {#each options as option}
      {@const optionWaste = reward && !option.disabled ? rewardStorageWaste(option.payment, stock, storageLimit) : {}}
      <button
        class="secondary"
        class:selected={!onPay && samePayment(option.payment, value)}
        class:has-storage-waste={Object.values(optionWaste).some(Boolean)}
        aria-label={`${optionLabel(option.payment)}${Object.values(optionWaste).some(Boolean) ? ` · ${wasteLabel(optionWaste, $currentLocale)}` : ''}`}
        aria-pressed={onPay ? undefined : samePayment(option.payment, value)}
        disabled={pending || option.disabled || (!onPay && options.length === 1)}
        onclick={() => (onPay ? onPay(option.payment) : choose(option.payment))}
      >
        {#if empty(option.payment)}{emptyLabel}{:else}
          {#if onPay && !costOnly}<span>{verb}</span>{/if}<ResourceAmount
            pile={option.payment}
            compact={costOnly || Object.values(option.payment).filter(Boolean).length > 1}
          />
        {/if}
        {#if Object.values(optionWaste).some(Boolean)}<small class="reward-option-waste" aria-hidden="true"><TriangleAlert size={13} /><ResourceText text={`${pileText(optionWaste)} will be lost to the storage limit`} /></small>{/if}
        {#if !onPay && samePayment(option.payment, value)}<Check size={14} />{/if}
      </button>
    {:else}{#if !minimal}<p class="inline-error">No affordable payment available.</p>{/if}{/each}
  </div>
{:else}
  <div class="payment-builder" role="group" aria-label={label}>
    {#if allocation && (!empty(allocation) || (reward && paid.length))}
      {#if Object.keys(fixed).length}<div class="payment-fixed">
          <span>{reward ? 'Included' : 'Fixed cost'}</span><ResourceAmount pile={fixed} />
        </div>{/if}
      <div class="payment-builder-amounts">
        {#each fields.filter((field) => field.amounts.length > 1) as field}
          {@const Icon = icons[field.resource]}
          <label
            ><span><Icon size={15} />{resourceNames[field.resource]}</span>
            <select
              aria-label={`${resourceNames[field.resource]} amount for ${label}`}
              disabled={pending}
              value={allocation[field.resource] ?? 0}
              onchange={(event) => setAmount(field.resource, Number(event.currentTarget.value))}
            >
              {#each field.amounts as amount}<option
                  value={amount}>{amount}</option
                >{/each}
            </select>
          </label>
        {/each}
      </div>
      {#if !minimal}<small class="payment-builder-hint"
        >Choose an amount; other resources adjust automatically.</small
      >
      <div class="payment-builder-total">
        <span>{reward ? 'You gain' : 'You pay'}</span><ResourceAmount pile={allocation} />
      </div>{/if}
      <div class="payment-builder-actions">
        {#if emptyOption}<button
            class="secondary"
            disabled={pending || emptyOption.disabled}
            onclick={() => (onPay ? onPay(emptyOption.payment) : choose(emptyOption.payment))}
            >{emptyLabel}</button
          >{/if}
        {#if onPay}<button
            class="primary"
            aria-label={optionLabel(allocation)}
            disabled={pending || !selected}
            onclick={() => selected && onPay?.(selected.payment)}>{verb}<Check size={15} /></button
          >{/if}
      </div>
    {:else if selected}
      <div class="payment-builder-actions">
        {#if paid.length}<button class="secondary" disabled={pending} onclick={() => choose(paid[0].payment)}
            >Choose payment</button
          >{/if}
        {#if onPay}<button
            class="primary"
            disabled={pending}
            onclick={() => selected && onPay?.(selected.payment)}>{emptyLabel}</button
          >{:else}<span>{optional ? 'Declined' : 'Free'}</span>{/if}
      </div>
    {:else if !minimal}<p class="inline-error">No affordable payment available.</p>{/if}
  </div>
{/if}
{#if options.length > 4 && hasWaste}<p class="reward-storage-warning" role="status"><TriangleAlert size={15} aria-hidden="true" /><ResourceText text="Storage limit:" /> <ResourceText text={`${pileText(waste)} will be lost to the storage limit`} /></p>{/if}

<style>
  .reward-storage-warning {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px;
    margin: 5px 0;
    font-size: 0.8rem;
    color: var(--warning, var(--ink));
  }
  .has-storage-waste { flex-wrap: wrap; }
  .reward-option-waste {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 3px;
    flex: 0 0 100%;
    font-size: 0.72rem;
    text-align: center;
    white-space: normal;
    color: var(--warning, var(--ink));
  }
  .reward-option-waste :global(svg) { flex-shrink: 0; }
</style>

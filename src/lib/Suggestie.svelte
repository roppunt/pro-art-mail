<script lang="ts">
  // Venster om een idee of wens voor de app door te geven. Gaat per mail naar de beheerder
  // (en daarmee naar de rondgang). Naam wordt per pc onthouden.
  import * as api from "./api";
  import Pictogram from "./Pictogram.svelte";

  let { account, sluit, klaar }: { account: string; sluit: () => void; klaar: () => void } = $props();

  let dialoog: HTMLDialogElement;
  let naam = $state(localStorage.getItem("suggestie-naam") ?? "");
  let tekst = $state("");
  let bezig = $state(false);
  let fout = $state("");

  $effect(() => {
    dialoog.showModal();
  });

  async function versturen() {
    if (!tekst.trim()) {
      fout = "Schrijf eerst je idee op.";
      return;
    }
    bezig = true;
    fout = "";
    try {
      localStorage.setItem("suggestie-naam", naam.trim());
      await api.stuurSuggestie(account, naam, tekst);
      klaar();
      dialoog.close();
    } catch (e) {
      fout = String(e);
    }
    bezig = false;
  }
</script>

<dialog bind:this={dialoog} onclose={sluit} aria-labelledby="sug-titel">
  <div class="kop">
    <h2 id="sug-titel">Idee voor deze mailapp</h2>
    <button type="button" class="sluit" aria-label="Sluiten" onclick={() => dialoog.close()}><Pictogram naam="sluiten" maat={18} /></button>
  </div>
  <p class="zacht">Mist er iets, is iets onhandig of heb je een wens? Schrijf het hier op. Het gaat naar Robert.</p>
  <label>
    Wat zou je anders of beter willen?
    <!-- svelte-ignore a11y_autofocus -->
    <textarea rows="7" bind:value={tekst} autofocus placeholder="Bijvoorbeeld: ik wil mails kunnen sorteren op afzender"></textarea>
  </label>
  <label>
    Je naam (mag leeg blijven)
    <input type="text" bind:value={naam} placeholder="Bijvoorbeeld: Eline" />
  </label>
  {#if fout}<p class="fout" role="alert">{fout}</p>{/if}
  <div class="knoppen">
    <button type="button" class="annuleer" onclick={() => dialoog.close()}>Annuleren</button>
    <button type="button" class="primair" disabled={bezig} onclick={versturen}>{bezig ? "Bezig met versturen…" : "Versturen"}</button>
  </div>
</dialog>

<style>
  dialog {
    width: min(560px, calc(100vw - 32px));
    padding: 24px 28px 28px;
    border: 1px solid var(--rand);
    border-radius: 16px;
    background: var(--vlak);
    color: var(--tekst);
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 0.35);
  }
  .kop {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }
  h2 {
    margin: 0;
    font-size: 20px;
  }
  .zacht {
    margin: 6px 0 16px;
    color: var(--tekst-zacht);
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-bottom: 14px;
    font-weight: 600;
  }
  textarea,
  input {
    padding: 10px 12px;
    border: 1px solid var(--rand);
    border-radius: 8px;
    background: var(--vlak);
    color: var(--tekst);
    font: inherit;
    font-weight: 400;
  }
  .sluit {
    width: 36px;
    height: 36px;
    display: grid;
    place-items: center;
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    color: var(--tekst-zacht);
  }
  .fout {
    color: #b42318;
  }
  .knoppen {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
  }
  .knoppen button {
    padding: 9px 16px;
    border-radius: 8px;
    border: 1px solid var(--rand);
    background: var(--vlak);
    color: var(--tekst);
    font: inherit;
  }
  .knoppen .primair {
    border-color: var(--accent);
    background: var(--accent);
    color: #fff;
  }
</style>

<svelte:head>
  <title>Wallpaper Studio</title>
</svelte:head>

<main>
  <div class="mark">W</div>
  <h1>Wallpaper Studio</h1>
  <p>Preparing your workspace…</p>
</main>

<style>
  main {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    color: #8d97a5;
  }

  .mark {
    width: 44px;
    height: 44px;
    border-radius: 12px;
    display: grid;
    place-items: center;
    background: #e6b450;
    color: #14110a;
    font-family: Bahnschrift, "Segoe UI", sans-serif;
    font-size: 24px;
    font-weight: 700;
  }

  h1 {
    margin: 8px 0 0;
    font-family: Bahnschrift, "Segoe UI", sans-serif;
    font-size: 20px;
    font-weight: 500;
    color: #e8ebef;
  }

  p {
    margin: 0;
    font-size: 12px;
  }
</style>

(() => {
  const checks = [...document.querySelectorAll("[data-check]")];
  const value = document.querySelector("#progress-value");
  const bar = document.querySelector("#progress-bar");
  const key = "hertztune-guide-progress-v1";
  if (!checks.length || !value || !bar) return;

  let saved = {};
  try { saved = JSON.parse(localStorage.getItem(key) || "{}"); } catch { saved = {}; }

  function render() {
    const done = checks.filter(item => item.checked).length;
    const percent = Math.round(done / checks.length * 100);
    value.textContent = percent + "%";
    bar.style.width = percent + "%";
    const state = Object.fromEntries(checks.map(item => [item.dataset.check, item.checked]));
    try { localStorage.setItem(key, JSON.stringify(state)); } catch {}
  }

  checks.forEach(item => {
    item.checked = saved[item.dataset.check] === true;
    item.addEventListener("change", render);
  });

  document.querySelector("#reset-progress")?.addEventListener("click", () => {
    checks.forEach(item => { item.checked = false; });
    render();
  });
  render();
})();
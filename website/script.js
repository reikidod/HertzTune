(() => {
  const button = document.querySelector(".menu-toggle");
  const navigation = document.querySelector("#primary-nav");
  if (!button || !navigation) return;

  const setMenu = (open) => {
    navigation.classList.toggle("open", open);
    button.setAttribute("aria-expanded", String(open));
    button.setAttribute("aria-label", open ? "Закрыть меню" : "Открыть меню");
  };

  button.addEventListener("click", () => {
    setMenu(button.getAttribute("aria-expanded") !== "true");
  });

  navigation.querySelectorAll("a").forEach((link) => {
    link.addEventListener("click", () => setMenu(false));
  });

  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") setMenu(false);
  });

  document.addEventListener("click", (event) => {
    if (!navigation.contains(event.target) && !button.contains(event.target)) {
      setMenu(false);
    }
  });

  const desktopQuery = window.matchMedia("(min-width: 761px)");
  desktopQuery.addEventListener?.("change", (event) => {
    if (event.matches) setMenu(false);
  });
})();
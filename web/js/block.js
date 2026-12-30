/** Gibt dem Titel des Blocks den Fokus, nachdem sich sein Inhalt neu gezeichnet hat. el liegt in einem Block der Einstellungen. */
export function focusTitle(el) {
  const title = el.closest('.panel')?.querySelector('summary, h2');
  if (title?.tagName === 'H2') title.tabIndex = -1;
  title?.focus({ preventScroll: true });
}

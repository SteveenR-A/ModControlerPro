/** Ancillary scans must not discard a successfully loaded catalog. */
export async function loadLibraryData<C, S, U>(loadCatalog: () => Promise<C>, loadState: () => Promise<S>, scan: () => Promise<U>) {
  const [catalog, state, untracked] = await Promise.allSettled([loadCatalog(), loadState(), scan()]);
  if (catalog.status === "rejected") throw catalog.reason;
  const warnings: string[] = [];
  if (state.status === "rejected") warnings.push(`Estado del juego: ${String(state.reason)}`);
  if (untracked.status === "rejected") warnings.push(`Búsqueda de mods externos: ${String(untracked.reason)}`);
  return { catalog: catalog.value, state: state.status === "fulfilled" ? state.value : null,
    untracked: untracked.status === "fulfilled" ? untracked.value : null, warnings };
}

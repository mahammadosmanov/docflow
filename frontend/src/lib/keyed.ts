// Some preview DTOs have no ID and can repeat. Count only identical identities,
// so inserting or filtering unrelated rows never changes a sibling's key.
export function keyed<T>(items: readonly T[], identity: (item: T) => readonly unknown[]) {
  const counts = new Map<string, number>();
  return items.map((item) => {
    const id = JSON.stringify(identity(item));
    const occurrence = counts.get(id) ?? 0;
    counts.set(id, occurrence + 1);
    return { item, key: `${id}:${occurrence}` };
  });
}
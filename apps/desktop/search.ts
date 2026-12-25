import samples from "./samples.json" with { type: "json" };

export function search(query: string) {
  const terms = query.toLowerCase().trim().split(/\s+/).filter(Boolean);
  return samples
    .map((file) => {
      const name = file.name.toLowerCase();
      const body = file.body.toLowerCase();
      const score = terms.reduce(
        (total, term) =>
          total + (name.includes(term) ? 2 : body.includes(term) ? 1 : 0),
        0,
      );
      return { ...file, score };
    })
    .filter((file) => !terms.length || file.score > 0)
    .sort((a, b) => b.score - a.score || b.date.localeCompare(a.date));
}

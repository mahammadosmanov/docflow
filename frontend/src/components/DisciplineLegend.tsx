import "./DisciplineLegend.css";

/** Written counterpart of a pixel bar: the color is never the only label. */
export function DisciplineLegend({ items }: {
  items: { discipline: string; label: string; value: string }[];
}) {
  return (
    <ul className="discipline-legend">
      {items.map((item) => (
        <li key={item.discipline}>
          <i className="discipline-chip" data-discipline={item.discipline} aria-hidden="true" />
          <span>{item.label}</span>
          <span className="muted">{item.value}</span>
        </li>
      ))}
    </ul>
  );
}

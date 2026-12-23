// Hex-enumeration slot grid (Section 29.5).
//
// The architecture is explicit: resource visualisation uses a slot grid
// ("hex-enumeration"), never an aggregate percentage. Each boolean is one
// discrete slot; the UI renders exactly one cell per slot so a user can count
// them. The glyphs are the hexadecimal digits 0-F for slots 0-15, then repeat.

const HEX_DIGITS = "0123456789ABCDEF";

interface HexSlotsProps {
  /** One boolean per slot; true = occupied/active. */
  slots: boolean[];
  /** Accessible label for the whole grid. */
  label: string;
}

export function HexSlots({ slots, label }: HexSlotsProps): JSX.Element {
  return (
    <div className="hex-slots" role="group" aria-label={label}>
      {slots.map((on, index) => (
        <span
          key={index}
          className={on ? "hex-slot hex-slot--on" : "hex-slot hex-slot--off"}
          title={`Slot ${index}: ${on ? "active" : "free"}`}
          aria-label={`Slot ${index} ${on ? "active" : "free"}`}
        >
          {HEX_DIGITS[index % 16]}
        </span>
      ))}
      {slots.length === 0 ? <span className="unknown">Unknown</span> : null}
    </div>
  );
}

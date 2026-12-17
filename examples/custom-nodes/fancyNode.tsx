interface Props {
  label: string;
  details: string[];
  stroke: string;
}

export const size = [210, 72];

export default function FancyNode({ label, details, stroke }: Props) {
  return (
    <div
      style={{
        height: '100%',
        boxSizing: 'border-box',
        padding: '12px 16px',
        borderRadius: 12,
        color: 'white',
        background: `linear-gradient(135deg, ${stroke}, #1c2430)`,
      }}
    >
      <strong>{label}</strong>
      <div style={{ fontSize: 12, opacity: 0.8 }}>{details.join(', ')}</div>
    </div>
  );
}

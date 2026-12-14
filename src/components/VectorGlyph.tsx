import React from "react";
import type { NormalizedVectorIcon } from "../lib/vectorIconRender";

interface VectorGlyphProps {
  icon: Pick<NormalizedVectorIcon, "width" | "height" | "mode" | "shapes">;
  color?: string;
  className?: string;
  style?: React.CSSProperties;
}

export const VectorGlyph: React.FC<VectorGlyphProps> = ({
  icon,
  color = "#FFFFFF",
  className = "w-5 h-5",
  style,
}) => {
  const isOutline = icon.mode === 0;

  return (
    <svg
      viewBox={`0 0 ${icon.width} ${icon.height}`}
      className={className}
      style={style}
      fill={isOutline ? "none" : color}
      stroke={isOutline ? color : "none"}
      strokeWidth={isOutline ? 2 : undefined}
      strokeLinecap={isOutline ? "round" : undefined}
      strokeLinejoin={isOutline ? "round" : undefined}
      aria-hidden="true"
    >
      {icon.shapes.map((shape, idx) => {
        const props: Record<string, string | number> = { key: idx };
        for (const [k, v] of Object.entries(shape.attrs)) {
          if (k === "sw") {
            props.strokeWidth = v;
          } else if (k === "fillRule" || k === "clipRule" || k === "cx" || k === "cy" || k === "r" || k === "rx" || k === "ry" || k === "x" || k === "y" || k === "x1" || k === "y1" || k === "x2" || k === "y2" || k === "width" || k === "height" || k === "d" || k === "points" || k === "opacity") {
            props[k] = v;
          } else if (k === "fill") {
            props.fill = v === "currentColor" ? color : v;
          } else if (k === "stroke") {
            props.stroke = v === "currentColor" ? color : v;
          }
        }
        return React.createElement(shape.tag, props);
      })}
    </svg>
  );
};

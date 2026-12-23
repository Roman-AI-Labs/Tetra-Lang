// Rolling speedup chart (Section 27.3), rendered with D3.
//
// The chart plots measured speedup points only. When there are no points it
// renders the explicit "Unknown / waiting for data" state rather than a flat
// fabricated line (Section 26.2 rule 1).

import { useEffect, useRef } from "react";
import * as d3 from "d3";
import type { SpeedupPoint } from "../lib/types";

interface SpeedupChartProps {
  series: SpeedupPoint[];
  /** Width/height of the SVG viewport. */
  width?: number;
  height?: number;
}

export function SpeedupChart({
  series,
  width = 360,
  height = 120,
}: SpeedupChartProps): JSX.Element {
  const ref = useRef<SVGSVGElement | null>(null);

  useEffect(() => {
    const svg = d3.select(ref.current);
    svg.selectAll("*").remove();

    if (series.length === 0) {
      svg
        .append("text")
        .attr("x", width / 2)
        .attr("y", height / 2)
        .attr("text-anchor", "middle")
        .attr("class", "chart-empty")
        .text("Waiting for measured data\u2026");
      return;
    }

    const margin = { top: 8, right: 8, bottom: 18, left: 28 };
    const innerW = width - margin.left - margin.right;
    const innerH = height - margin.top - margin.bottom;

    const x = d3
      .scaleLinear()
      .domain([0, Math.max(1, series.length - 1)])
      .range([0, innerW]);

    const maxY = Math.max(1.0, d3.max(series, (d) => d.speedup) ?? 1.0);
    const y = d3.scaleLinear().domain([0, maxY * 1.1]).range([innerH, 0]);

    const g = svg
      .append("g")
      .attr("transform", `translate(${margin.left},${margin.top})`);

    // 1.0x reference line: the break-even point.
    g.append("line")
      .attr("class", "chart-baseline")
      .attr("x1", 0)
      .attr("x2", innerW)
      .attr("y1", y(1.0))
      .attr("y2", y(1.0));

    const line = d3
      .line<SpeedupPoint>()
      .x((_, i) => x(i))
      .y((d) => y(d.speedup));

    g.append("path")
      .datum(series)
      .attr("class", "chart-line")
      .attr("fill", "none")
      .attr("d", line);

    g.selectAll("circle")
      .data(series)
      .join("circle")
      .attr("class", "chart-point")
      .attr("cx", (_, i) => x(i))
      .attr("cy", (d) => y(d.speedup))
      .attr("r", 2.5);

    // Y axis (0 .. maxY).
    g.append("g")
      .attr("class", "chart-axis")
      .call(d3.axisLeft(y).ticks(3));
  }, [series, width, height]);

  return (
    <svg
      ref={ref}
      className="speedup-chart"
      width={width}
      height={height}
      role="img"
      aria-label="Rolling measured speedup"
    />
  );
}

import React, { useState } from 'react'
import {
  LineChart, Line, XAxis, YAxis, Tooltip, CartesianGrid,
  ResponsiveContainer,
} from 'recharts'
import { useRanking, useRankingHistory } from '@/api/hooks'
import { useAuth } from '@/auth/AuthContext'
import { useSettings } from '@/lib/settings'
import { ErrorBox, Loading } from '@/components/Status'
import { formatDateLong, formattedScore, pointsDisplay } from '@/lib/format'
import type { RankingHistoryMatch, RankingHistorySeries } from '@/api/types'

const COL_PX = 20
const MAX_X_TICKS = 12
const MOBILE_CHART_HEIGHT = 320
const DESKTOP_CHART_HEIGHT = 500

// Golden-angle hue stepping spreads colors evenly around the wheel so that
// even adjacent users (by id) get visually distinct lines, no matter how
// many series are plotted.
const GOLDEN_ANGLE = 137.508

function userColor(colorIndex: number): string {
  const hue = (colorIndex * GOLDEN_ANGLE) % 360
  return `hsl(${hue.toFixed(0)}, 55%, 55%)`
}

// Stable per-user color, independent of sort order: keyed by user id so a
// given user always renders the same color across re-renders and views.
function assignColors(series: RankingHistorySeries[]): Map<number, string> {
  const byId = [...series].sort((a, b) => a.user.id - b.user.id)
  return new Map(byId.map((s, i) => [s.user.id, userColor(i)]))
}

function tierOpacity(finalRank: number, total: number): number {
  const frac = finalRank / total
  return frac <= 0.15 || frac > 0.65 ? 0.3 : 0.13
}

function xTicks(matchCount: number): number[] {
  if (matchCount <= MAX_X_TICKS) return Array.from({ length: matchCount }, (_, i) => i + 1)
  const step = Math.ceil(matchCount / MAX_X_TICKS)
  const ticks: number[] = []
  for (let x = 1; x < matchCount; x += step) ticks.push(x)
  ticks.push(matchCount)
  return ticks
}

const Y_TICK_TARGET = 8

// Points are odds-based and fractional, so a plain "nice round number" step
// (1/2/5 * 10^n) keeps the axis dense and readable instead of collapsing to
// one or two integer ticks.
// Always ends exactly on `max` (like the bump chart always shows position 1
// at the top) so the current highest score is labeled, even if that means
// the last gap is shorter than the others.
function yTicks(max: number): number[] {
  if (max <= 0) return [0, 1]
  const roughStep = max / Y_TICK_TARGET
  const exponent = Math.floor(Math.log10(roughStep))
  const fraction = roughStep / 10 ** exponent
  const niceFraction = fraction <= 1 ? 1 : fraction <= 2 ? 2 : fraction <= 5 ? 5 : 10
  const step = niceFraction * 10 ** exponent
  const ticks: number[] = []
  for (let v = 0; v + step / 2 < max; v += step) ticks.push(Math.round(v * 100) / 100)
  ticks.push(Math.round(max * 100) / 100)
  return ticks
}

function getLineProps(
  s: RankingHistorySeries,
  meId: number | undefined,
  favorites: Set<number>,
  highlightedIds: Set<number>,
  finalRankMap: Map<number, number>,
  totalUsers: number,
  colorMap: Map<number, string>,
): { stroke: string; strokeWidth: number; strokeOpacity: number } {
  const uid = s.user.id
  const finalRank = finalRankMap.get(uid) ?? totalUsers
  const color = colorMap.get(uid) ?? '#6b7280'

  // Selecting a user only emphasizes that line (full opacity + thicker stroke).
  // Everyone else always keeps their normal tier opacity, so the background
  // doesn't visually shift just because something got selected.
  if (uid === meId) {
    if (highlightedIds.has(uid)) return { stroke: '#12A751', strokeWidth: 2.5, strokeOpacity: 1 }
    return                              { stroke: '#12A751', strokeWidth: 1,   strokeOpacity: tierOpacity(finalRank, totalUsers) }
  }
  if (favorites.has(uid)) {
    if (highlightedIds.has(uid)) return { stroke: '#f59e0b', strokeWidth: 1.8, strokeOpacity: 1 }
    return                              { stroke: '#f59e0b', strokeWidth: 1,   strokeOpacity: tierOpacity(finalRank, totalUsers) }
  }
  if (highlightedIds.has(uid))  return { stroke: color, strokeWidth: 2,   strokeOpacity: 1 }
  return                               { stroke: color, strokeWidth: 1,   strokeOpacity: tierOpacity(finalRank, totalUsers) }
}

interface EndDotProps { cx?: number; cy?: number; index?: number }

function makeEndDot(rank: number, color: string, lastMatchIdx: number) {
  return function EndDot({ cx, cy, index }: EndDotProps) {
    if (cx == null || cy == null || index !== lastMatchIdx) return null
    return (
      <g>
        <circle cx={cx} cy={cy} r={3} fill={color} />
        <text x={cx + 5} y={cy + 4} fontSize={9} fill={color} fontWeight={700}>{`#${rank}`}</text>
      </g>
    )
  }
}

interface PayloadEntry {
  dataKey: string
  value: number
  stroke: string
}

interface CustomTooltipProps {
  active?: boolean
  label?: number
  payload?: PayloadEntry[]
  matches: RankingHistoryMatch[]
  series: RankingHistorySeries[]
  userMap: Map<string, string>
  meId?: number
  hoveredUserId: string | null
}

function CustomTooltip({ active, label, payload, matches, series, userMap, meId, hoveredUserId }: CustomTooltipProps) {
  if (!active || label == null || !payload?.length) return null
  const matchIdx = label - 1
  const match = matches[matchIdx]
  if (!match) return null
  const score =
    match.result_a != null && match.result_b != null
      ? formattedScore(match.result_a, match.result_b)
      : '–:–'

  const hoveredEntry = hoveredUserId ? payload.find(p => p.dataKey === hoveredUserId) : null
  if (!hoveredEntry) return null

  const uid = parseInt(hoveredEntry.dataKey, 10)
  if (!Number.isFinite(uid)) return null
  const userSeries = series.find(s => s.user.id === uid)
  const pts = userSeries?.points[matchIdx] ?? hoveredEntry.value
  const pos = userSeries?.positions[matchIdx] ?? null
  const isMe = hoveredEntry.dataKey === String(meId)

  return (
    <div className="card card-body w-52 py-2 text-xs shadow-lg">
      <p className="mb-1 font-semibold text-ink">
        Mecz #{label}: {match.team_a} {score} {match.team_b}
      </p>
      <p className="text-muted">{formatDateLong(match.start)}</p>
      <div className="mt-2 border-t border-line pt-2">
        <div className="flex items-center gap-1.5">
          <span
            className="inline-block h-2 w-2.5 shrink-0 rounded-sm"
            style={{ backgroundColor: hoveredEntry.stroke }}
          />
          <span className={`truncate ${isMe ? 'font-semibold text-brand' : 'text-ink'}`}>
            {userMap.get(hoveredEntry.dataKey) ?? '—'}
          </span>
        </div>
        <p className="mt-1 font-bold text-ink tabular-nums">
          {pointsDisplay(pts)} pkt
          {pos != null && (
            <span className="ml-2 text-xs font-normal text-muted">({pos}. miejsce)</span>
          )}
        </p>
      </div>
    </div>
  )
}

interface LegendProps {
  sortedSeries: RankingHistorySeries[]
  colorMap: Map<number, string>
  highlightedIds: Set<number>
  favorites: Set<number>
  meId?: number
  onToggle: (id: number) => void
  onClear: () => void
  maxHeight?: number
}
function Legend({ sortedSeries, colorMap, highlightedIds, favorites, meId, onToggle, onClear, maxHeight }: LegendProps) {
  return (
    <div>
      {highlightedIds.size > 0 && (
        <div className="border-b border-line px-3 py-2">
          <button
            type="button"
            onClick={onClear}
            className="text-xs text-brand hover:underline"
          >
            Wyczyść ({highlightedIds.size})
          </button>
        </div>
      )}
      <ul
        className="divide-y divide-line/60"
        style={maxHeight ? { maxHeight, overflowY: 'auto' } : undefined}
      >
        {sortedSeries.map(s => {
          const uid = s.user.id
          const isMe = uid === meId
          const isFav = favorites.has(uid)
          const isSelected = highlightedIds.has(uid)
          const lineColor = isMe ? '#12A751' : isFav ? '#f59e0b' : (colorMap.get(uid) ?? '#6b7280')

          return (
            <li key={uid}>
              <button
                type="button"
                onClick={() => onToggle(uid)}
                className={`flex w-full items-center gap-2 px-3 py-2 text-left text-xs transition-colors hover:bg-surface ${
                  isSelected ? 'bg-surface font-semibold' : ''
                }`}
              >
                <span
                  className="inline-block h-2.5 w-4 shrink-0 rounded-sm"
                  style={{ backgroundColor: lineColor, opacity: isSelected || isMe || isFav ? 1 : 0.5 }}
                />
                <span className={`flex-1 truncate ${isMe ? 'font-semibold text-brand' : 'text-ink'}`}>
                  {s.user.username}
                  {isMe && <span className="ml-1 text-[10px] font-normal">(Ty)</span>}
                  {isFav && !isMe && <span className="ml-1 text-yellow-500">★</span>}
                </span>
                {isSelected && (
                  <i className="fas fa-check text-brand" aria-hidden="true" />
                )}
              </button>
            </li>
          )
        })}
      </ul>
    </div>
  )
}

interface Props {
  enabled: boolean
}

export default function RankingPointsChart({ enabled }: Props) {
  const { data, isLoading, isError } = useRankingHistory(enabled)
  const rewarded = useRanking().data?.rewarded_positions ?? 0
  const { user: me } = useAuth()
  const { favoriteUserIds } = useSettings()
  const [highlightedIds, setHighlightedIds] = useState<Set<number>>(() =>
    me?.id != null ? new Set([me.id]) : new Set()
  )
  const [hoveredUserId, setHoveredUserId] = useState<string | null>(null)
  const [legendOpen, setLegendOpen] = useState(false)

  if (isLoading) return <Loading />
  if (isError || !data) return <ErrorBox />

  const { matches, series } = data

  if (matches.length === 0) {
    return <div className="card card-body text-center text-muted">Brak zakończonych meczów</div>
  }

  const favorites = new Set(favoriteUserIds)
  const totalUsers = series.length
  const lastIdx = matches.length - 1

  const finalRankMap = new Map(series.map(s => [s.user.id, s.positions[lastIdx] ?? totalUsers]))
  const userMap = new Map(series.map(s => [String(s.user.id), s.user.username]))
  const colorMap = assignColors(series)

  const sortedSeries = [...series].sort((a, b) =>
    a.user.username.localeCompare(b.user.username, undefined, { sensitivity: 'base' })
  )

  const PRIZE_BOUNDARY_KEY = '__prizeBoundary'

  // The points needed to be "in the money" moves after every match, not just
  // the final one — recompute the cutoff per match index instead of pinning
  // it to the current standings, so the line traces its actual history.
  const prizeBoundary: (number | null)[] = matches.map((_, i) => {
    if (rewarded <= 0) return null
    const inPrizeAtI = series.filter(s => (s.positions[i] ?? totalUsers) <= rewarded)
    return inPrizeAtI.length > 0 ? Math.min(...inPrizeAtI.map(s => s.points[i])) : null
  })
  const hasPrizeBoundary = prizeBoundary.some(v => v != null)

  type Row = { x: number } & Record<string, number>
  const rows: Row[] = matches.map((_, i) => {
    const row: Row = { x: i + 1 }
    series.forEach(s => { row[String(s.user.id)] = s.points[i] })
    if (prizeBoundary[i] != null) row[PRIZE_BOUNDARY_KEY] = prizeBoundary[i] as number
    return row
  })

  const globalMax = series.length > 0 ? Math.max(...series.flatMap(s => s.points)) : 100

  const toggleHighlight = (id: number) =>
    setHighlightedIds(prev => {
      const next = new Set(prev)
      if (next.has(id)) next.delete(id)
      else next.add(id)
      return next
    })
  const clearHighlight = () => setHighlightedIds(new Set())

  const chartWidth = Math.max(matches.length * COL_PX, 600)
  const desktopChartHeight = DESKTOP_CHART_HEIGHT
  const xDomain: [number, number] = matches.length === 1 ? [0.5, 1.5] : [1, matches.length]
  const yAxisTicks = yTicks(globalMax)
  const yDomain: [number, number] = [0, yAxisTicks[yAxisTicks.length - 1]]

  const sortedForRender = [...series].sort((a, b) => {
    const rank = (s: RankingHistorySeries) => {
      if (s.user.id === me?.id)          return 3
      if (favorites.has(s.user.id))      return 2
      if (highlightedIds.has(s.user.id)) return 1
      return 0
    }
    return rank(a) - rank(b)
  })

  const chart = (
    <LineChart
      data={rows}
      margin={{ top: 20, right: 40, bottom: 16, left: 8 }}
      onMouseLeave={() => setHoveredUserId(null)}
    >
      <CartesianGrid horizontal vertical={false} strokeDasharray="4 4" stroke="#E4E4E4" />
      <XAxis dataKey="x" type="number" domain={xDomain} ticks={xTicks(matches.length)} />
      <YAxis domain={yDomain} ticks={yAxisTicks} width={40}
        tickFormatter={(v: number) => pointsDisplay(v)} />
      {hasPrizeBoundary && (
        <Line
          dataKey={PRIZE_BOUNDARY_KEY}
          stroke="#f59e0b"
          strokeDasharray="5 4"
          strokeWidth={1.5}
          dot={false}
          activeDot={false}
          isAnimationActive={false}
          connectNulls
        />
      )}
      <Tooltip
        content={
          <CustomTooltip
            matches={matches}
            series={series}
            userMap={userMap}
            meId={me?.id}
            hoveredUserId={hoveredUserId}
          />
        }
      />
      {sortedForRender.map(s => {
          const uid = String(s.user.id)
          const props = getLineProps(s, me?.id, favorites, highlightedIds, finalRankMap, totalUsers, colorMap)
          const finalRank = finalRankMap.get(s.user.id) ?? totalUsers
          const showEndLabel = finalRank <= 3 && s.user.id !== me?.id && !favorites.has(s.user.id)

          return (
            // recharts dot type expects ReactElement; function components returning null need this cast
            <Line
              key={uid}
              dataKey={uid}
              stroke={props.stroke}
              strokeWidth={props.strokeWidth}
              strokeOpacity={props.strokeOpacity}
              dot={showEndLabel ? makeEndDot(finalRank, props.stroke, lastIdx) as unknown as React.ReactElement : false}
              activeDot={{
                r: 4,
                onMouseEnter: () => setHoveredUserId(uid),
                onMouseLeave: () => setHoveredUserId(null),
                onClick: () => toggleHighlight(s.user.id),
              }}
              isAnimationActive={false}
              connectNulls
            />
          )
        })}
    </LineChart>
  )

  return (
    <>
      {/* Mobile layout */}
      <div className="lg:hidden">
        <div className="card overflow-hidden px-2 pb-2 pt-3">
          <div className="flex items-stretch">
            <div className="flex shrink-0 items-center justify-center" style={{ width: 16 }}>
              <span
                className="text-[10px] font-medium text-muted"
                style={{ writingMode: 'vertical-rl', transform: 'rotate(180deg)', whiteSpace: 'nowrap' }}
              >
                Punkty
              </span>
            </div>
            <div className="min-w-0 flex-1 overflow-x-auto">
              <div style={{ minWidth: chartWidth }}>
                <ResponsiveContainer width="100%" height={MOBILE_CHART_HEIGHT}>
                  {chart}
                </ResponsiveContainer>
              </div>
            </div>
          </div>
          <p className="mt-1 text-center text-[10px] font-medium text-muted">Numer meczu</p>
          {hasPrizeBoundary && (
            <p className="mt-1 flex items-center justify-center gap-1.5 text-[10px] font-medium text-muted">
              <span className="inline-block h-0 w-4 border-t-2 border-dashed border-[#f59e0b]" />
              strefa nagród (próg do wygranej)
            </p>
          )}
        </div>
        <div className="card mt-3 overflow-hidden">
          <button
            type="button"
            onClick={() => setLegendOpen(o => !o)}
            className="flex w-full items-center justify-between px-4 py-3 text-sm font-semibold text-ink"
          >
            <span>
              <i className="fas fa-list mr-2 text-muted" aria-hidden="true" />
              Gracze
              {highlightedIds.size > 0 && (
                <span className="ml-2 text-xs font-normal text-brand">
                  ({highlightedIds.size} zaznaczonych)
                </span>
              )}
            </span>
            <i className={`fas fa-chevron-${legendOpen ? 'up' : 'down'} text-muted`} aria-hidden="true" />
          </button>
          {legendOpen && (
            <div className="border-t border-line">
              <Legend
                sortedSeries={sortedSeries}
                colorMap={colorMap}
                highlightedIds={highlightedIds}
                favorites={favorites}
                meId={me?.id}
                onToggle={toggleHighlight}
                onClear={clearHighlight}
              />
            </div>
          )}
        </div>
      </div>

      {/* Desktop layout */}
      <div className="hidden lg:flex lg:items-start lg:gap-4">
        <div className="card min-w-0 flex-1 overflow-hidden px-2 pb-2 pt-3">
          <div className="flex items-stretch">
            <div className="flex shrink-0 items-center justify-center" style={{ width: 20 }}>
              <span
                className="text-xs font-medium text-muted"
                style={{ writingMode: 'vertical-rl', transform: 'rotate(180deg)', whiteSpace: 'nowrap' }}
              >
                Skumulowane punkty
              </span>
            </div>
            <div className="min-w-0 flex-1 overflow-x-auto">
              <div style={{ minWidth: chartWidth }}>
                <ResponsiveContainer width="100%" height={desktopChartHeight}>
                  {chart}
                </ResponsiveContainer>
              </div>
            </div>
          </div>
          <p className="mt-1 text-center text-xs font-medium text-muted">Numer meczu</p>
          {hasPrizeBoundary && (
            <p className="mt-1 flex items-center justify-center gap-1.5 text-xs font-medium text-muted">
              <span className="inline-block h-0 w-4 border-t-2 border-dashed border-[#f59e0b]" />
              strefa nagród (próg do wygranej)
            </p>
          )}
        </div>
        <div className="card w-48 shrink-0 overflow-hidden">
          <Legend
            sortedSeries={sortedSeries}
            colorMap={colorMap}
            highlightedIds={highlightedIds}
            favorites={favorites}
            meId={me?.id}
            onToggle={toggleHighlight}
            onClear={clearHighlight}
            maxHeight={desktopChartHeight}
          />
        </div>
      </div>
    </>
  )
}

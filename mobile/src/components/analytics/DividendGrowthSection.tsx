import { MaterialCommunityIcons } from '@expo/vector-icons';
import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  Animated,
  Easing,
  Pressable,
  StyleSheet,
  Text,
  TouchableOpacity,
  View,
} from 'react-native';
import { useTheme } from '../../context/ThemeContext';
import { DividendGrowthPeriod, Holding } from '../../types';
import { formatTicker, StockLogo } from '../common/StockLogo';

const DONUT_SIZE = 148;
const DONUT_HALF = DONUT_SIZE / 2;
const DONUT_INNER = 78;

interface GrowthAssetItem {
  ticker: string;
  name: string;
  growthPercent: number;
  annualDividend: number;
}

interface GrowthBucketItem {
  bucket: string;
  count: number;
  percentage: number;
  color: string;
  assets: GrowthAssetItem[];
}

interface PortfolioYearItem {
  yearsAgo: number;
  label: string;
  periodStart: string;
  periodEnd: string;
  growthPercent: number | null;
  assetCount: number;
}

interface HistoricalGrowthData {
  items: Array<{ year: number; amount: number; yoy: number | null }>;
  cagr: number | null;
}

interface DividendGrowthSectionProps {
  holdings: Holding[];
  historicalGrowth: HistoricalGrowthData;
}

const BUCKET_DEFS: Array<{ label: string; color: string; match: (g: number) => boolean }> = [
  { label: '>11%/year', color: '#1f8a8c', match: (g) => g > 11.0 },
  { label: '8-11%/year', color: '#63b3c0', match: (g) => g >= 8.0 && g <= 11.0 },
  { label: '5-8%/year', color: '#f5cf47', match: (g) => g >= 5.0 && g < 8.0 },
  { label: '3-5%/year', color: '#60a5fa', match: (g) => g >= 3.0 && g < 5.0 },
  { label: '<3%/year', color: '#f97316', match: (g) => g < 3.0 },
];

const YEAR_LABELS = ['Last 12M', '1–2Y Ago', '2–3Y Ago', '3–4Y Ago', '4–5Y Ago'];

function weightedAverage(
  entries: Array<{ holding: Holding; rate: number }>
): { avg: number | null; count: number } {
  let weightedSum = 0;
  let totalWeight = 0;
  let simpleSum = 0;
  let count = 0;

  for (const { holding, rate } of entries) {
    if (!Number.isFinite(rate)) continue;
    count += 1;
    simpleSum += rate;
    const weight =
      holding.annual_dividend && holding.annual_dividend > 0
        ? holding.annual_dividend
        : holding.market_value || 0;
    if (weight > 0) {
      weightedSum += rate * weight;
      totalWeight += weight;
    }
  }

  if (count === 0) return { avg: null, count: 0 };
  const val = totalWeight > 0 ? weightedSum / totalWeight : simpleSum / count;
  return { avg: Math.round(val * 100) / 100, count };
}

function buildBreakdown(entries: Array<{ holding: Holding; rate: number }>): GrowthBucketItem[] {
  const total = entries.length;
  if (total === 0) return [];
  const out: GrowthBucketItem[] = [];

  for (const def of BUCKET_DEFS) {
    const matched = entries
      .filter((e) => def.match(e.rate))
      .map((e) => ({
        ticker: e.holding.ticker,
        name: e.holding.name || formatTicker(e.holding.ticker),
        growthPercent: Math.round(e.rate * 100) / 100,
        annualDividend: Math.round((e.holding.annual_dividend || 0) * 100) / 100,
      }))
      .sort((a, b) => b.growthPercent - a.growthPercent);

    if (matched.length === 0) continue;
    out.push({
      bucket: def.label,
      count: matched.length,
      percentage: Math.round((matched.length / total) * 1000) / 10,
      color: def.color,
      assets: matched,
    });
  }
  return out;
}

const formatSignedPct = (val: number | null | undefined, suffix = '%'): string => {
  if (val === null || val === undefined || !Number.isFinite(val)) return '—';
  return `${val > 0 ? '+' : ''}${val.toFixed(2)}${suffix}`;
};

export const DividendGrowthSection: React.FC<DividendGrowthSectionProps> = ({
  holdings,
  historicalGrowth,
}) => {
  const { theme, isSketch } = useTheme();
  const [breakdownMode, setBreakdownMode] = useState<'5y' | '1y'>('5y');
  const [selectedBucket, setSelectedBucket] = useState<string | null>(null);
  const [openInfo, setOpenInfo] = useState<'12m' | '5y' | null>(null);
  const [sweepDone, setSweepDone] = useState(false);

  const sweepAnim = useRef(new Animated.Value(0)).current;
  const selectAnim = useRef(new Animated.Value(1)).current;

  const {
    growth1y,
    growth5y,
    count1y,
    count5y,
    breakdown5y,
    breakdown1y,
    yearlyGrowth,
  } = useMemo(() => {
    const active = holdings.filter((h) => h.quantity > 0);
    const entries1y: Array<{ holding: Holding; rate: number }> = [];
    const entries5y: Array<{ holding: Holding; rate: number }> = [];
    const parsedHistories: Array<{ holding: Holding; history: DividendGrowthPeriod[] }> = [];

    for (const h of active) {
      if (typeof h.div_growth_1y === 'number' && Number.isFinite(h.div_growth_1y)) {
        entries1y.push({ holding: h, rate: h.div_growth_1y });
      }
      if (typeof h.div_growth_5y === 'number' && Number.isFinite(h.div_growth_5y)) {
        entries5y.push({ holding: h, rate: h.div_growth_5y });
      }
      if (h.div_growth_history) {
        try {
          const hist = JSON.parse(h.div_growth_history) as DividendGrowthPeriod[];
          if (Array.isArray(hist)) {
            parsedHistories.push({ holding: h, history: hist });
          }
        } catch {
          // ignore malformed cached JSON
        }
      }
    }

    const avg1y = weightedAverage(entries1y);
    const avg5y = weightedAverage(entries5y);

    const yearly: PortfolioYearItem[] = [];
    for (let k = 0; k < YEAR_LABELS.length; k++) {
      let periodStart = '';
      let periodEnd = '';
      const matched: Array<{ holding: Holding; rate: number }> = [];
      for (const item of parsedHistories) {
        const period = item.history.find((p) => p.years_ago === k);
        if (!period) continue;
        if (!periodStart) {
          periodStart = period.period_start;
          periodEnd = period.period_end;
        }
        if (typeof period.growth_percent === 'number' && Number.isFinite(period.growth_percent)) {
          matched.push({ holding: item.holding, rate: period.growth_percent });
        }
      }
      if (matched.length > 0) {
        const avg = weightedAverage(matched);
        yearly.push({
          yearsAgo: k,
          label: YEAR_LABELS[k],
          periodStart,
          periodEnd,
          growthPercent: avg.avg,
          assetCount: avg.count,
        });
      }
    }

    return {
      growth1y: avg1y.avg,
      growth5y: avg5y.avg,
      count1y: avg1y.count,
      count5y: avg5y.count,
      breakdown5y: buildBreakdown(entries5y),
      breakdown1y: buildBreakdown(entries1y),
      yearlyGrowth: yearly,
    };
  }, [holdings]);

  const breakdown = breakdownMode === '5y' ? breakdown5y : breakdown1y;
  const totalAssets = useMemo(
    () => breakdown.reduce((sum, b) => sum + b.count, 0),
    [breakdown]
  );
  const activeBucket = useMemo(
    () => breakdown.find((b) => b.bucket === selectedBucket) || null,
    [breakdown, selectedBucket]
  );

  const donutSlices = useMemo(() => {
    if (totalAssets === 0) return [];
    let cursorDeg = 0;
    return breakdown.map((item) => {
      const rawDeg = (item.count / totalAssets) * 360;
      const gapDeg = breakdown.length > 1 ? Math.min(2.5, rawDeg * 0.25) : 0;
      const visibleDeg = Math.max(1.2, rawDeg - gapDeg);
      const startDeg = cursorDeg;
      cursorDeg = startDeg + rawDeg;
      const subArcs: Array<{ start: number; sweep: number }> = [];
      if (visibleDeg > 180) {
        subArcs.push({ start: startDeg, sweep: 180 });
        subArcs.push({ start: startDeg + 179.5, sweep: visibleDeg - 179.5 });
      } else {
        subArcs.push({ start: startDeg, sweep: visibleDeg });
      }
      return { ...item, startDeg, subArcs };
    });
  }, [breakdown, totalAssets]);

  useEffect(() => {
    if (donutSlices.length === 0) return;
    setSweepDone(false);
    sweepAnim.setValue(0);
    const anim = Animated.timing(sweepAnim, {
      toValue: 1,
      duration: 600,
      easing: Easing.out(Easing.cubic),
      useNativeDriver: true,
    });
    anim.start(({ finished }) => {
      if (finished) setSweepDone(true);
    });
    return () => anim.stop();
  }, [donutSlices.length, breakdownMode, sweepAnim]);

  useEffect(() => {
    selectAnim.setValue(0.88);
    Animated.spring(selectAnim, {
      toValue: 1,
      friction: 7,
      tension: 120,
      useNativeDriver: true,
    }).start();
  }, [selectedBucket, selectAnim]);

  const rightMaskRotate = sweepAnim.interpolate({
    inputRange: [0, 0.5, 1],
    outputRange: ['0deg', '180deg', '180deg'],
  });
  const leftMaskRotate = sweepAnim.interpolate({
    inputRange: [0, 0.5, 1],
    outputRange: ['0deg', '0deg', '180deg'],
  });

  const maxYearlyAbs = useMemo(() => {
    let max = 5;
    for (const yr of yearlyGrowth) {
      if (yr.growthPercent !== null) {
        max = Math.max(max, Math.abs(yr.growthPercent));
      }
    }
    return max;
  }, [yearlyGrowth]);

  const hasPerAssetData =
    growth1y !== null ||
    growth5y !== null ||
    breakdown.length > 0 ||
    yearlyGrowth.length > 0;

  return (
    <View style={styles.wrapper}>
      {/* Dividend Growth 12M & 5Y KPI Cards + Assets Breakdown Donut */}
      <View
        style={[
          styles.card,
          {
            backgroundColor: theme.cardBg,
            borderColor: theme.cardBorder,
            borderWidth: isSketch ? 2 : 1,
          },
        ]}
      >
        <View style={styles.headerRow}>
          <View style={{ flex: 1 }}>
            <Text style={[styles.cardTitle, { color: theme.textPrimary }]}>
              Dividend Growth (1Y &amp; 5Y)
            </Text>
            <Text style={styles.cardSubtitle}>
              Income-weighted per-share dividend growth across holdings
            </Text>
          </View>
        </View>

        {!hasPerAssetData && (
          <View style={styles.syncNotice}>
            <Text style={styles.syncNoticeText}>
              Run Sync Now to load Yahoo 5Y dividend history for 1Y &amp; 5Y metrics.
            </Text>
          </View>
        )}

        {/* Card 1: Last 12 Months (Teal Banner matching screenshot) */}
        <TouchableOpacity
          activeOpacity={0.88}
          onPress={() => setOpenInfo((v) => (v === '12m' ? null : '12m'))}
          style={[styles.kpiBanner, styles.kpiTeal]}
        >
          <View style={styles.kpiTitleRow}>
            <Text style={styles.kpiTitleText}>Dividend Growth, Last 12 months</Text>
            <MaterialCommunityIcons name="information-outline" size={16} color="#ccfbf1" />
          </View>
          <Text style={styles.kpiBigValue}>{formatSignedPct(growth1y)}</Text>
          <Text style={styles.kpiSubtext}>
            {count1y > 0
              ? `${count1y} asset${count1y === 1 ? '' : 's'} • Year-on-Year (YoY)`
              : 'Sync to calculate 1Y payout growth'}
          </Text>
          {openInfo === '12m' && (
            <Text style={styles.kpiInfoText}>
              Income-weighted per-share YoY change comparing trailing 12-month payouts against the previous 12 months.
            </Text>
          )}
        </TouchableOpacity>

        {/* Card 2: Last 5 Years (Slate Charcoal Banner matching screenshot) */}
        <TouchableOpacity
          activeOpacity={0.88}
          onPress={() => setOpenInfo((v) => (v === '5y' ? null : '5y'))}
          style={[styles.kpiBanner, styles.kpiSlate]}
        >
          <View style={styles.kpiTitleRow}>
            <Text style={styles.kpiTitleText}>Dividend Growth, Last 5 years</Text>
            <MaterialCommunityIcons name="information-outline" size={16} color="#e2e8f0" />
          </View>
          <View style={styles.kpiInlineValue}>
            <Text style={styles.kpiBigValue}>{formatSignedPct(growth5y)}</Text>
            {growth5y !== null && <Text style={styles.kpiUnitText}> per year</Text>}
          </View>
          <Text style={styles.kpiSubtext}>
            {count5y > 0
              ? `${count5y} asset${count5y === 1 ? '' : 's'} • 5Y annualized CAGR`
              : 'Requires 5+ years of Yahoo dividend history'}
          </Text>
          {openInfo === '5y' && (
            <Text style={styles.kpiInfoText}>
              Income-weighted 5-year annualized dividend CAGR across holdings with at least 5 full years of payout history.
            </Text>
          )}
        </TouchableOpacity>

        {/* Assets Breakdown Donut Card */}
        <View style={[styles.breakdownBox, isSketch && styles.sketchBorder]}>
          <View style={styles.breakdownHeader}>
            <View style={{ flex: 1 }}>
              <Text style={[styles.breakdownTitle, { color: theme.textPrimary }]}>
                Assets Breakdown
              </Text>
              <Text style={styles.cardSubtitle}>
                {breakdownMode === '5y'
                  ? 'By Dividend Growth per Year (5Y CAGR)'
                  : 'By Year-on-Year Growth (Last 12 Months)'}
              </Text>
            </View>
            <TouchableOpacity
              onPress={() => {
                setBreakdownMode((m) => (m === '5y' ? '1y' : '5y'));
                setSelectedBucket(null);
              }}
              style={styles.filterPill}
            >
              <MaterialCommunityIcons name="tune-variant" size={14} color="#ffffff" />
              <Text style={styles.filterPillText}>
                {breakdownMode === '5y' ? '5Y / yr' : '12M YoY'}
              </Text>
            </TouchableOpacity>
          </View>

          {breakdown.length === 0 ? (
            <Text style={styles.emptyText}>
              {breakdownMode === '5y'
                ? 'Sync portfolio for 5-year CAGR buckets (or tap 5Y / yr to view 12M).'
                : 'Sync portfolio to calculate 12-month asset growth buckets.'}
            </Text>
          ) : (
            <View style={styles.donutRow}>
              <Pressable onPress={() => setSelectedBucket(null)} style={styles.donutStage}>
                {donutSlices.map((slice) => {
                  const isSelected = selectedBucket === slice.bucket;
                  const isDimmed = selectedBucket !== null && !isSelected;
                  return (
                    <Animated.View
                      key={slice.bucket}
                      pointerEvents="none"
                      style={[
                        styles.donutLayer,
                        isSelected && { transform: [{ scale: selectAnim }] },
                        isDimmed && { opacity: 0.3 },
                      ]}
                    >
                      {slice.subArcs.map((arc, idx) => (
                        <View
                          key={idx}
                          style={[
                            styles.donutLayer,
                            { transform: [{ rotate: `${arc.start}deg` }] },
                          ]}
                        >
                          <View style={styles.rightHalfClip}>
                            <View
                              style={[
                                styles.arcRotator,
                                { transform: [{ rotate: `${arc.sweep}deg` }] },
                              ]}
                            >
                              <View
                                style={[styles.leftHalfFill, { backgroundColor: slice.color }]}
                              />
                            </View>
                          </View>
                        </View>
                      ))}
                    </Animated.View>
                  );
                })}

                {!sweepDone && (
                  <View pointerEvents="none" style={styles.donutLayer}>
                    <View style={styles.rightHalfClip}>
                      <Animated.View
                        style={[styles.arcRotator, { transform: [{ rotate: rightMaskRotate }] }]}
                      >
                        <View style={[styles.rightMaskFill, { backgroundColor: '#f8fafc' }]} />
                      </Animated.View>
                    </View>
                    <View style={styles.leftHalfClip}>
                      <Animated.View
                        style={[styles.leftArcRotator, { transform: [{ rotate: leftMaskRotate }] }]}
                      >
                        <View style={[styles.leftHalfFill, { backgroundColor: '#f8fafc' }]} />
                      </Animated.View>
                    </View>
                  </View>
                )}

                <View pointerEvents="none" style={styles.donutCenter}>
                  <Text style={styles.donutCenterCount}>
                    {activeBucket ? activeBucket.count : totalAssets}
                  </Text>
                  <Text style={styles.donutCenterLabel} numberOfLines={1}>
                    {activeBucket ? activeBucket.bucket : 'Assets'}
                  </Text>
                </View>
              </Pressable>

              <View style={styles.legendCol}>
                {breakdown.map((item) => {
                  const active = selectedBucket === item.bucket;
                  return (
                    <TouchableOpacity
                      key={item.bucket}
                      onPress={() =>
                        setSelectedBucket((prev) => (prev === item.bucket ? null : item.bucket))
                      }
                      style={[styles.legendRow, active && styles.legendRowActive]}
                    >
                      <View style={[styles.legendSwatch, { backgroundColor: item.color }]} />
                      <Text style={[styles.legendText, { color: theme.textPrimary }]} numberOfLines={1}>
                        {item.count}, {item.bucket}
                      </Text>
                    </TouchableOpacity>
                  );
                })}
              </View>
            </View>
          )}

          {activeBucket && (
            <View style={styles.bucketAssetsList}>
              <View style={styles.bucketAssetsHeader}>
                <Text style={styles.bucketAssetsTitle}>
                  {activeBucket.bucket} ({activeBucket.count})
                </Text>
                <TouchableOpacity onPress={() => setSelectedBucket(null)}>
                  <Text style={styles.clearLink}>Show all</Text>
                </TouchableOpacity>
              </View>
              {activeBucket.assets.map((asset) => (
                <View key={asset.ticker} style={styles.assetRow}>
                  <StockLogo ticker={asset.ticker} size={28} />
                  <View style={{ flex: 1, marginLeft: 10 }}>
                    <Text style={[styles.assetTicker, { color: theme.textPrimary }]}>
                      {formatTicker(asset.ticker)}
                    </Text>
                    <Text style={styles.assetName} numberOfLines={1}>
                      {asset.name}
                    </Text>
                  </View>
                  <View style={{ alignItems: 'flex-end' }}>
                    <Text
                      style={[
                        styles.assetGrowth,
                        { color: asset.growthPercent >= 0 ? '#059669' : '#dc2626' },
                      ]}
                    >
                      {formatSignedPct(asset.growthPercent)}
                    </Text>
                    <Text style={styles.assetIncome}>€{asset.annualDividend.toFixed(0)}/yr</Text>
                  </View>
                </View>
              ))}
            </View>
          )}
        </View>
      </View>

      {/* Year-on-Year Breakdown (Year 1..5 trailing YoY) */}
      {yearlyGrowth.length > 0 && (
        <View
          style={[
            styles.card,
            {
              backgroundColor: theme.cardBg,
              borderColor: theme.cardBorder,
              borderWidth: isSketch ? 2 : 1,
            },
          ]}
        >
          <View style={styles.headerRow}>
            <View style={{ flex: 1 }}>
              <Text style={[styles.cardTitle, { color: theme.textPrimary }]}>
                Dividend Growth by Year (Year-on-Year)
              </Text>
              <Text style={styles.cardSubtitle}>
                Income-weighted YoY per-share change across the last 5 years
              </Text>
            </View>
            {growth5y !== null && (
              <View style={styles.cagrBadge}>
                <Text style={styles.cagrBadgeText}>
                  5Y: {formatSignedPct(growth5y, '%/yr')}
                </Text>
              </View>
            )}
          </View>

          <View style={styles.yearlyList}>
            {yearlyGrowth.map((yr) => {
              const pct = yr.growthPercent ?? 0;
              const isPos = pct >= 0;
              const barPct = Math.min(100, Math.max(6, (Math.abs(pct) / maxYearlyAbs) * 100));
              const endYear = yr.periodEnd ? yr.periodEnd.slice(0, 4) : '';
              return (
                <View key={yr.yearsAgo} style={styles.yearlyRow}>
                  <View style={styles.yearlyMeta}>
                    <Text style={[styles.yearlyLabel, { color: theme.textPrimary }]}>
                      {endYear ? `${endYear} · ${yr.label}` : yr.label}
                    </Text>
                    <Text style={styles.yearlySub}>
                      {yr.periodStart.slice(0, 7)} → {yr.periodEnd.slice(0, 7)} ({yr.assetCount} assets)
                    </Text>
                  </View>
                  <View style={styles.yearlyTrack}>
                    <View
                      style={[
                        styles.yearlyFill,
                        {
                          width: `${barPct}%`,
                          backgroundColor: isPos ? '#1f8a8c' : '#dc2626',
                        },
                      ]}
                    />
                  </View>
                  <Text
                    style={[
                      styles.yearlyValue,
                      {
                        color:
                          yr.growthPercent === null
                            ? '#94a3b8'
                            : isPos
                            ? '#059669'
                            : '#dc2626',
                      },
                    ]}
                  >
                    {formatSignedPct(yr.growthPercent, '% YoY')}
                  </Text>
                </View>
              );
            })}
          </View>
        </View>
      )}

      {/* Existing Calendar-Year Realized Dividend Growth */}
      {historicalGrowth.items.length > 0 && (
        <View
          style={[
            styles.card,
            {
              backgroundColor: theme.cardBg,
              borderColor: theme.cardBorder,
              borderWidth: isSketch ? 2 : 1,
            },
          ]}
        >
          <View style={styles.headerRow}>
            <View style={{ flex: 1 }}>
              <View style={styles.titleWithIcon}>
                <MaterialCommunityIcons name="history" size={20} color="#059669" />
                <Text style={[styles.cardTitle, { color: theme.textPrimary }]}>
                  Historical Dividend Growth
                </Text>
              </View>
              <Text style={styles.cardSubtitle}>
                Received dividend cash flows by calendar year
              </Text>
            </View>
            {historicalGrowth.cagr !== null && (
              <View style={styles.cagrBadge}>
                <Text style={styles.cagrBadgeText}>
                  CAGR: {historicalGrowth.cagr > 0 ? '+' : ''}
                  {historicalGrowth.cagr.toFixed(1)}%
                </Text>
              </View>
            )}
          </View>

          <View style={styles.historyGrid}>
            {historicalGrowth.items.map((item) => (
              <View key={item.year} style={[styles.historyItem, isSketch && styles.sketchBorder]}>
                <Text style={styles.historyYear}>{item.year}</Text>
                <Text style={[styles.historyAmount, { color: theme.textPrimary }]}>
                  €{item.amount.toFixed(2)}
                </Text>
                {item.yoy !== null ? (
                  <Text
                    style={[
                      styles.historyYoy,
                      { color: item.yoy >= 0 ? '#059669' : '#dc2626' },
                    ]}
                  >
                    {item.yoy >= 0 ? '+' : ''}
                    {item.yoy.toFixed(1)}% YoY
                  </Text>
                ) : (
                  <Text style={styles.historyYoyBase}>Baseline</Text>
                )}
              </View>
            ))}
          </View>
        </View>
      )}
    </View>
  );
};

const styles = StyleSheet.create({
  wrapper: {
    gap: 14,
  },
  card: {
    borderRadius: 16,
    padding: 16,
    shadowColor: '#000',
    shadowOpacity: 0.04,
    shadowOffset: { width: 0, height: 2 },
    shadowRadius: 8,
    elevation: 2,
  },
  sketchBorder: {
    borderStyle: 'dashed',
    borderColor: '#0f172a',
  },
  headerRow: {
    flexDirection: 'row',
    justifyContent: 'space-between',
    alignItems: 'flex-start',
    marginBottom: 10,
    gap: 8,
  },
  titleWithIcon: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: 6,
  },
  cardTitle: {
    fontSize: 16,
    fontWeight: '700',
  },
  cardSubtitle: {
    fontSize: 12,
    color: '#64748b',
    marginTop: 2,
  },
  syncNotice: {
    backgroundColor: '#fef3c7',
    borderRadius: 10,
    paddingHorizontal: 12,
    paddingVertical: 8,
    marginBottom: 10,
  },
  syncNoticeText: {
    fontSize: 12,
    color: '#92400e',
    fontWeight: '600',
  },
  kpiBanner: {
    borderRadius: 14,
    paddingVertical: 16,
    paddingHorizontal: 14,
    alignItems: 'center',
    marginBottom: 10,
  },
  kpiTeal: {
    backgroundColor: '#0d6e6e',
  },
  kpiSlate: {
    backgroundColor: '#4b5563',
  },
  kpiTitleRow: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: 6,
  },
  kpiTitleText: {
    color: '#f8fafc',
    fontSize: 14,
    fontWeight: '600',
  },
  kpiInlineValue: {
    flexDirection: 'row',
    alignItems: 'baseline',
    marginTop: 4,
  },
  kpiBigValue: {
    color: '#ffffff',
    fontSize: 26,
    fontWeight: '800',
    marginTop: 4,
  },
  kpiUnitText: {
    color: '#e2e8f0',
    fontSize: 15,
    fontWeight: '600',
  },
  kpiSubtext: {
    color: 'rgba(241, 245, 249, 0.85)',
    fontSize: 11,
    marginTop: 4,
  },
  kpiInfoText: {
    marginTop: 10,
    paddingHorizontal: 10,
    paddingVertical: 8,
    borderRadius: 10,
    backgroundColor: 'rgba(0,0,0,0.22)',
    color: '#f8fafc',
    fontSize: 11,
    lineHeight: 16,
    textAlign: 'center',
  },
  breakdownBox: {
    backgroundColor: '#f8fafc',
    borderRadius: 14,
    padding: 14,
    borderWidth: 1,
    borderColor: '#e2e8f0',
    marginTop: 2,
  },
  breakdownHeader: {
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'space-between',
    marginBottom: 12,
    gap: 8,
  },
  breakdownTitle: {
    fontSize: 15,
    fontWeight: '700',
  },
  filterPill: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: 5,
    backgroundColor: '#0f766e',
    paddingHorizontal: 10,
    paddingVertical: 6,
    borderRadius: 8,
  },
  filterPillText: {
    color: '#ffffff',
    fontSize: 11,
    fontWeight: '700',
  },
  emptyText: {
    fontSize: 12,
    color: '#64748b',
    textAlign: 'center',
    paddingVertical: 14,
  },
  donutRow: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: 14,
  },
  donutStage: {
    width: DONUT_SIZE,
    height: DONUT_SIZE,
    alignItems: 'center',
    justifyContent: 'center',
    position: 'relative',
  },
  donutLayer: {
    position: 'absolute',
    width: DONUT_SIZE,
    height: DONUT_SIZE,
  },
  rightHalfClip: {
    position: 'absolute',
    left: DONUT_HALF,
    width: DONUT_HALF,
    height: DONUT_SIZE,
    overflow: 'hidden',
  },
  leftHalfClip: {
    position: 'absolute',
    left: 0,
    width: DONUT_HALF,
    height: DONUT_SIZE,
    overflow: 'hidden',
  },
  arcRotator: {
    position: 'absolute',
    left: -DONUT_HALF,
    width: DONUT_SIZE,
    height: DONUT_SIZE,
    borderRadius: DONUT_HALF,
    overflow: 'hidden',
  },
  leftArcRotator: {
    position: 'absolute',
    left: 0,
    width: DONUT_SIZE,
    height: DONUT_SIZE,
    borderRadius: DONUT_HALF,
    overflow: 'hidden',
  },
  leftHalfFill: {
    width: DONUT_HALF,
    height: DONUT_SIZE,
  },
  rightMaskFill: {
    position: 'absolute',
    left: DONUT_HALF,
    width: DONUT_HALF,
    height: DONUT_SIZE,
  },
  donutCenter: {
    width: DONUT_INNER,
    height: DONUT_INNER,
    borderRadius: DONUT_INNER / 2,
    backgroundColor: '#ffffff',
    alignItems: 'center',
    justifyContent: 'center',
    paddingHorizontal: 6,
    shadowColor: '#000',
    shadowOpacity: 0.08,
    shadowOffset: { width: 0, height: 1 },
    shadowRadius: 3,
    elevation: 2,
  },
  donutCenterCount: {
    fontSize: 17,
    fontWeight: '800',
    color: '#0f172a',
  },
  donutCenterLabel: {
    fontSize: 11,
    fontWeight: '600',
    color: '#475569',
    textAlign: 'center',
  },
  legendCol: {
    flex: 1,
    gap: 8,
  },
  legendRow: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: 8,
    paddingHorizontal: 8,
    paddingVertical: 5,
    borderRadius: 8,
  },
  legendRowActive: {
    backgroundColor: '#e2e8f0',
  },
  legendSwatch: {
    width: 11,
    height: 11,
    borderRadius: 2,
  },
  legendText: {
    fontSize: 13,
    fontWeight: '600',
  },
  bucketAssetsList: {
    marginTop: 12,
    paddingTop: 10,
    borderTopWidth: 1,
    borderTopColor: '#e2e8f0',
    gap: 8,
  },
  bucketAssetsHeader: {
    flexDirection: 'row',
    justifyContent: 'space-between',
    alignItems: 'center',
  },
  bucketAssetsTitle: {
    fontSize: 12,
    fontWeight: '700',
    color: '#334155',
  },
  clearLink: {
    fontSize: 11,
    fontWeight: '700',
    color: '#0f766e',
  },
  assetRow: {
    flexDirection: 'row',
    alignItems: 'center',
    backgroundColor: '#ffffff',
    borderRadius: 10,
    paddingHorizontal: 10,
    paddingVertical: 8,
    borderWidth: 1,
    borderColor: '#e2e8f0',
  },
  assetTicker: {
    fontSize: 13,
    fontWeight: '700',
  },
  assetName: {
    fontSize: 11,
    color: '#64748b',
  },
  assetGrowth: {
    fontSize: 12,
    fontWeight: '800',
  },
  assetIncome: {
    fontSize: 10,
    color: '#64748b',
  },
  yearlyList: {
    gap: 10,
  },
  yearlyRow: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: 10,
  },
  yearlyMeta: {
    width: 118,
  },
  yearlyLabel: {
    fontSize: 12,
    fontWeight: '700',
  },
  yearlySub: {
    fontSize: 10,
    color: '#64748b',
  },
  yearlyTrack: {
    flex: 1,
    height: 8,
    borderRadius: 4,
    backgroundColor: '#e2e8f0',
    overflow: 'hidden',
  },
  yearlyFill: {
    height: '100%',
    borderRadius: 4,
  },
  yearlyValue: {
    width: 86,
    textAlign: 'right',
    fontSize: 12,
    fontWeight: '700',
  },
  cagrBadge: {
    backgroundColor: '#d1fae5',
    paddingHorizontal: 10,
    paddingVertical: 4,
    borderRadius: 10,
  },
  cagrBadgeText: {
    fontSize: 11,
    fontWeight: '700',
    color: '#065f46',
  },
  historyGrid: {
    flexDirection: 'row',
    flexWrap: 'wrap',
    gap: 10,
  },
  historyItem: {
    width: '47%',
    backgroundColor: '#f8fafc',
    borderRadius: 12,
    padding: 12,
    borderWidth: 1,
    borderColor: '#e2e8f0',
  },
  historyYear: {
    fontSize: 11,
    fontWeight: '700',
    color: '#64748b',
  },
  historyAmount: {
    fontSize: 16,
    fontWeight: '800',
    marginTop: 2,
  },
  historyYoy: {
    fontSize: 11,
    fontWeight: '700',
    marginTop: 2,
  },
  historyYoyBase: {
    fontSize: 11,
    color: '#94a3b8',
    marginTop: 2,
  },
});

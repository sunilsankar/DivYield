import { MaterialCommunityIcons } from '@expo/vector-icons';
import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  Animated,
  Easing,
  GestureResponderEvent,
  Modal,
  Pressable,
  ScrollView,
  StyleSheet,
  Text,
  TouchableOpacity,
  View,
} from 'react-native';
import { useTheme } from '../../context/ThemeContext';
import { DividendEvent, Holding, PortfolioSummary } from '../../types';
import { formatTicker, StockLogo } from '../common/StockLogo';

interface DashboardViewProps {
  summary: PortfolioSummary;
  holdings: Holding[];
  dividends: DividendEvent[];
  onNavigateTab: (tab: any) => void;
}

function getCurrencySymbol(code?: string): string {
  switch ((code || 'EUR').toUpperCase()) {
    case 'USD': return '$';
    case 'GBP': return '£';
    case 'GBX': return 'p';
    case 'EUR': return '€';
    default: return `${code} `;
  }
}

const SECTOR_COLORS = [
  '#2563eb',
  '#059669',
  '#d97706',
  '#7c3aed',
  '#0891b2',
  '#db2777',
  '#4f46e5',
  '#65a30d',
  '#64748b',
];

const DONUT_SIZE = 188;
const DONUT_HALF = DONUT_SIZE / 2;
const DONUT_RING = 26;
const DONUT_INNER = DONUT_SIZE - DONUT_RING * 2;

export const DashboardView: React.FC<DashboardViewProps> = ({
  summary,
  holdings,
  dividends,
  onNavigateTab,
}) => {
  const { theme, isSketch } = useTheme();
  const isPositive = summary.unrealized_pnl >= 0;
  const currSym = getCurrencySymbol(summary.account_currency);

  const currentYear = new Date().getFullYear();
  const [selectedYear, setSelectedYear] = useState(currentYear);
  const [yearPickerOpen, setYearPickerOpen] = useState(false);
  const [selectedSector, setSelectedSector] = useState<string | null>(null);

  // Years that can be picked: the ones in the data plus the current year and
  // the forecast year.
  const availableYears = useMemo(() => {
    const years = new Set<number>([currentYear, currentYear + 1]);
    for (const d of dividends) {
      const y = parseInt((d.payment_date || '').slice(0, 4), 10);
      if (!isNaN(y)) years.add(y);
    }
    return Array.from(years).sort((a, b) => a - b);
  }, [dividends, currentYear]);

  // Derive metrics in a single pass
  const { totalReceivedAllTime, ttmDividends, forecastNext12Months } = useMemo(() => {
    const now = new Date();
    const todayStr = now.toISOString().slice(0, 10);
    const forward12 = new Date(now);
    forward12.setFullYear(forward12.getFullYear() + 1);
    const forward12Str = forward12.toISOString().slice(0, 10);

    const cutoff = new Date();
    cutoff.setFullYear(cutoff.getFullYear() - 1);
    const cutoffStr = cutoff.toISOString().slice(0, 10);

    let allTime = 0;
    let ttm = 0;
    let forecast12 = 0;

    for (const d of dividends) {
      const amt = d.amount || 0;
      if (d.status === 'RECEIVED') {
        allTime += amt;
        const date = d.payment_date || '';
        if (date >= cutoffStr) ttm += amt;
      } else {
        const date = d.payment_date || '';
        // ponytail: filter upcoming/forecast dividends to forward 12-month window (matches web)
        if (!date || (date >= todayStr && date <= forward12Str)) {
          forecast12 += amt;
        }
      }
    }

    return {
      totalReceivedAllTime: allTime,
      ttmDividends: ttm,
      forecastNext12Months: forecast12,
    };
  }, [dividends]);

  // Everything that belongs to the picked year: the monthly bars and the
  // received/forecast totals of that year.
  const { monthlySeries, yearReceived, yearForecast } = useMemo(() => {
    const months = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
    const series = months.map(m => ({ month: m, received: 0, forecast: 0 }));
    const prefix = String(selectedYear);
    let received = 0;
    let forecast = 0;

    for (const d of dividends) {
      const date = d.payment_date || '';
      if (!date.startsWith(prefix)) continue;
      const idx = parseInt(date.slice(5, 7), 10) - 1;
      const amount = d.amount || 0;
      if (d.status === 'RECEIVED') {
        received += amount;
        if (idx >= 0 && idx < 12) series[idx].received += amount;
      } else {
        forecast += amount;
        if (idx >= 0 && idx < 12) series[idx].forecast += amount;
      }
    }

    return { monthlySeries: series, yearReceived: received, yearForecast: forecast };
  }, [dividends, selectedYear]);

  // Max for bar chart
  const maxMonthly = useMemo(() => {
    let max = 1;
    for (const m of monthlySeries) {
      const sum = (m.received || 0) + (m.forecast || 0);
      if (sum > max) max = sum;
    }
    return max;
  }, [monthlySeries]);

  const recentDividends = useMemo(
    () => dividends.filter((div) => div.status === 'RECEIVED').slice(0, 6),
    [dividends]
  );

  // Portfolio allocation grouped by sector using totalPortfolioValue as the
  // denominator so percentages and center value match Total Portfolio Value.
  const { sectorAllocation, holdingsSum, totalPortfolioValue } = useMemo(() => {
    const totals = new Map<string, number>();
    let sum = 0;

    for (const h of holdings) {
      const val = h.market_value || 0;
      if (!Number.isFinite(val) || val <= 0) continue;
      const sector = h.sector && h.sector.trim().length > 0 ? h.sector.trim() : 'Other';
      totals.set(sector, (totals.get(sector) || 0) + val);
      sum += val;
    }

    const totalVal =
      summary.total_value > 0 ? summary.total_value : sum + (summary.free_cash || 0);

    const items = Array.from(totals.entries())
      .sort((a, b) => b[1] - a[1])
      .map(([sector, value], index) => ({
        sector,
        value,
        percentage: totalVal > 0 ? (value / totalVal) * 100 : 0,
        ringShare: sum > 0 ? (value / sum) * 100 : 0,
        color: SECTOR_COLORS[index % SECTOR_COLORS.length],
      }));

    return { sectorAllocation: items, holdingsSum: sum, totalPortfolioValue: totalVal };
  }, [holdings, summary.total_value, summary.free_cash]);

  const activeAllocation = useMemo(
    () => sectorAllocation.find((item) => item.sector === selectedSector) || null,
    [sectorAllocation, selectedSector]
  );

  // Precompute circular slice angles & <=180deg sub-arcs for the donut ring.
  const donutSlices = useMemo(() => {
    let cursorDeg = 0;
    return sectorAllocation.map((item) => {
      const rawDeg = (item.ringShare / 100) * 360;
      const gapDeg = sectorAllocation.length > 1 ? Math.min(2.5, rawDeg * 0.25) : 0;
      const visibleDeg = Math.max(1.2, rawDeg - gapDeg);
      const startDeg = cursorDeg;
      const endDeg = startDeg + rawDeg;
      cursorDeg = endDeg;

      const subArcs: Array<{ start: number; sweep: number }> = [];
      if (visibleDeg > 180) {
        subArcs.push({ start: startDeg, sweep: 180 });
        subArcs.push({ start: startDeg + 179.5, sweep: visibleDeg - 179.5 });
      } else {
        subArcs.push({ start: startDeg, sweep: visibleDeg });
      }

      return { ...item, startDeg, endDeg, subArcs };
    });
  }, [sectorAllocation, holdingsSum]);

  const sweepAnim = useRef(new Animated.Value(0)).current;
  const selectAnim = useRef(new Animated.Value(1)).current;
  const [sweepDone, setSweepDone] = useState(false);

  useEffect(() => {
    if (donutSlices.length === 0) return;
    setSweepDone(false);
    sweepAnim.setValue(0);
    const anim = Animated.timing(sweepAnim, {
      toValue: 1,
      duration: 900,
      easing: Easing.out(Easing.cubic),
      useNativeDriver: true,
    });
    anim.start(({ finished }) => {
      if (finished) setSweepDone(true);
    });
    return () => anim.stop();
  }, [donutSlices, sweepAnim]);

  useEffect(() => {
    if (selectedSector === null) return;
    selectAnim.setValue(0);
    const anim = Animated.timing(selectAnim, {
      toValue: 1,
      duration: 200,
      easing: Easing.out(Easing.quad),
      useNativeDriver: true,
    });
    anim.start();
    return () => anim.stop();
  }, [selectedSector, selectAnim]);

  const rightMaskRotate = sweepAnim.interpolate({
    inputRange: [0, 0.5, 1],
    outputRange: ['0deg', '180deg', '180deg'],
  });
  const leftMaskRotate = sweepAnim.interpolate({
    inputRange: [0, 0.5, 1],
    outputRange: ['0deg', '0deg', '180deg'],
  });
  const dimmedOpacity = selectAnim.interpolate({
    inputRange: [0, 1],
    outputRange: [1, 0.45],
  });
  const activeSliceScale = selectAnim.interpolate({
    inputRange: [0, 1],
    outputRange: [1, 1.045],
  });

  const handleDonutPress = (e: GestureResponderEvent) => {
    const { locationX, locationY } = e.nativeEvent;
    const dx = locationX - DONUT_HALF;
    const dy = locationY - DONUT_HALF;
    const dist = Math.hypot(dx, dy);
    if (dist < DONUT_INNER / 2 - 4 || dist > DONUT_HALF + 8) {
      setSelectedSector(null);
      return;
    }
    const angle = ((Math.atan2(dx, -dy) * 180) / Math.PI + 360) % 360;
    const hit = donutSlices.find((s) => angle >= s.startDeg && angle < s.endDeg);
    if (hit) {
      setSelectedSector((prev) => (prev === hit.sector ? null : hit.sector));
    }
  };

  if (holdings.length === 0) {
    return (
      <ScrollView contentContainerStyle={styles.emptyContainer}>
        <View
          style={[
            styles.emptyCard,
            {
              backgroundColor: theme.cardBg,
              borderColor: theme.cardBorder,
              borderWidth: isSketch ? 2 : 1,
            },
          ]}
        >
          <MaterialCommunityIcons name="wallet-outline" size={48} color={theme.accent} />
          <Text style={[styles.emptyTitle, { color: theme.textPrimary }]}>Welcome to DivYield</Text>
          <Text style={styles.emptyText}>
            Your local portfolio is empty. Add your read-only Trading 212 API key in Settings and press Sync to load your live holdings and dividends.
          </Text>
          <TouchableOpacity
            style={[styles.emptyButton, { backgroundColor: theme.accent }, isSketch && styles.sketchBorder]}
            onPress={() => onNavigateTab('settings')}
            activeOpacity={0.8}
          >
            <Text style={styles.emptyButtonText}>Go to Settings</Text>
          </TouchableOpacity>
        </View>
      </ScrollView>
    );
  }

  return (
    <>
      <ScrollView
        style={[styles.container, { backgroundColor: theme.background }]}
        contentContainerStyle={styles.content}
      >
      {/* Portfolio Card */}
      <View
        style={[
          styles.heroCard,
          isSketch && {
            backgroundColor: '#18181b',
            borderWidth: 2,
            borderColor: '#000000',
          },
        ]}
      >
        <Text style={styles.heroLabel}>Total Portfolio Value</Text>
        <Text style={styles.heroValue}>
          {currSym}{summary.total_value.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}
        </Text>

        <View style={styles.heroReturnRow}>
          <View style={[styles.pnlPill, isPositive ? styles.pnlPillPositive : styles.pnlPillNegative]}>
            <MaterialCommunityIcons
              name={isPositive ? 'arrow-top-right' : 'arrow-bottom-right'}
              size={16}
              color={isPositive ? '#059669' : '#dc2626'}
            />
            <Text style={[styles.pnlText, isPositive ? styles.pnlTextPositive : styles.pnlTextNegative]}>
              {isPositive ? '+' : ''}{currSym}{summary.unrealized_pnl.toFixed(2)} ({isPositive ? '+' : ''}{summary.pnl_percent.toFixed(2)}%)
            </Text>
          </View>
        </View>

        <View style={styles.heroFooter}>
          <View style={styles.heroFooterCol}>
            <Text style={styles.footerLabel}>Invested Basis</Text>
            <Text style={styles.footerValue}>{currSym}{summary.total_invested.toFixed(2)}</Text>
          </View>
          <View style={styles.heroFooterCol}>
            <Text style={styles.footerLabel}>Free Cash</Text>
            <Text style={styles.footerValue}>{currSym}{summary.free_cash.toFixed(2)}</Text>
          </View>
          <View style={styles.heroFooterCol}>
            <Text style={styles.footerLabel}>Holdings</Text>
            <Text style={styles.footerValue}>{summary.holdings_count}</Text>
          </View>
        </View>
      </View>

      {/* 4 Stat Cards */}
      <View style={styles.gridRow}>
        <View
          style={[
            styles.statCard,
            {
              backgroundColor: theme.cardBg,
              borderColor: theme.cardBorder,
              borderWidth: isSketch ? 2 : 1,
            },
          ]}
        >
          <Text style={styles.statLabel}>Total Received</Text>
          <Text style={[styles.statValue, { color: theme.textPrimary }]}>
            {currSym}{totalReceivedAllTime.toFixed(2)}
          </Text>
          <Text style={styles.statSub}>All time cash</Text>
        </View>
        <View
          style={[
            styles.statCard,
            {
              backgroundColor: theme.cardBg,
              borderColor: theme.cardBorder,
              borderWidth: isSketch ? 2 : 1,
            },
          ]}
        >
          <Text style={styles.statLabel}>
            {selectedYear === currentYear
              ? 'Received YTD'
              : selectedYear > currentYear
              ? `Forecast ${selectedYear}`
              : `Received ${selectedYear}`}
          </Text>
          <Text style={[styles.statValue, { color: theme.textPrimary }]}>
            {currSym}
            {(selectedYear > currentYear ? yearForecast : yearReceived).toFixed(2)}
          </Text>
          <Text style={styles.statSub}>
            {selectedYear === currentYear
              ? `In ${currentYear}`
              : selectedYear > currentYear
              ? 'Projected dividends'
              : 'Full year cash'}
          </Text>
        </View>
      </View>

      <View style={styles.gridRow}>
        <View
          style={[
            styles.statCard,
            {
              backgroundColor: theme.cardBg,
              borderColor: theme.cardBorder,
              borderWidth: isSketch ? 2 : 1,
            },
          ]}
        >
          <Text style={styles.statLabel}>Next 12M Forecast</Text>
          <Text style={[styles.statValue, { color: '#2563eb' }]}>
            {currSym}{forecastNext12Months.toFixed(2)}
          </Text>
          <Text style={styles.statSub}>Projected dividends</Text>
        </View>
        <View
          style={[
            styles.statCard,
            {
              backgroundColor: theme.cardBg,
              borderColor: theme.cardBorder,
              borderWidth: isSketch ? 2 : 1,
            },
          ]}
        >
          <Text style={styles.statLabel}>Monthly Avg</Text>
          <Text style={[styles.statValue, { color: theme.textPrimary }]}>
            {currSym}{((forecastNext12Months > 0 ? forecastNext12Months : ttmDividends) / 12).toFixed(2)}
          </Text>
          <Text style={styles.statSub}>Run-rate / mo</Text>
        </View>
      </View>

      {/* Monthly Chart */}
      <View
        style={[
          styles.chartCard,
          {
            backgroundColor: theme.cardBg,
            borderColor: theme.cardBorder,
            borderWidth: isSketch ? 2 : 1,
          },
        ]}
      >
        <View style={styles.cardHeaderRow}>
          <View>
            <Text style={[styles.cardTitle, { color: theme.textPrimary }]}>
              Monthly Dividends
            </Text>
            <View style={styles.legendRow}>
              <View style={styles.legendItem}>
                <View style={[styles.legendDot, { backgroundColor: '#059669' }]} />
                <Text style={styles.legendText}>Paid</Text>
              </View>
              <View style={styles.legendItem}>
                <View style={[styles.legendDot, { backgroundColor: '#3b82f6' }]} />
                <Text style={styles.legendText}>Forecast</Text>
              </View>
            </View>
          </View>
          <TouchableOpacity
            onPress={() => setYearPickerOpen(true)}
            style={styles.yearButton}
            accessibilityLabel="Select year"
          >
            <Text style={styles.yearButtonText}>{selectedYear}</Text>
            <MaterialCommunityIcons name="chevron-down" size={14} color="#2563eb" />
          </TouchableOpacity>
        </View>

        <View style={styles.barsContainer}>
          {monthlySeries.map((item, idx) => {
            const receivedPct = maxMonthly > 0 ? (item.received / maxMonthly) * 100 : 0;
            const forecastPct = maxMonthly > 0 ? (item.forecast / maxMonthly) * 100 : 0;

            return (
              <View key={idx} style={styles.barCol}>
                <View style={styles.barTrack}>
                  {forecastPct > 0 && (
                    <View
                      style={[
                        styles.barFill,
                        {
                          height: `${Math.min(100, Math.max(3, forecastPct))}%`,
                          backgroundColor: '#3b82f6',
                          borderTopLeftRadius: 3,
                          borderTopRightRadius: 3,
                        },
                      ]}
                    />
                  )}
                  {receivedPct > 0 && (
                    <View
                      style={[
                        styles.barFill,
                        {
                          height: `${Math.min(100, Math.max(3, receivedPct))}%`,
                          backgroundColor: '#059669',
                          borderTopLeftRadius: forecastPct > 0 ? 0 : 3,
                          borderTopRightRadius: forecastPct > 0 ? 0 : 3,
                        },
                      ]}
                    />
                  )}
                </View>
                <Text style={styles.barLabel}>{item.month}</Text>
              </View>
            );
          })}
        </View>
      </View>

      {/* Portfolio Allocation */}
      <View
        style={[
          styles.chartCard,
          {
            backgroundColor: theme.cardBg,
            borderColor: theme.cardBorder,
            borderWidth: isSketch ? 2 : 1,
          },
        ]}
      >
        <View style={styles.allocationHeaderRow}>
          <View style={styles.allocationTitleRow}>
            <Text style={[styles.cardTitle, { color: theme.textPrimary }]}>
              Portfolio Allocation
            </Text>
            <MaterialCommunityIcons name="chart-donut" size={18} color={theme.accent} />
          </View>
          <View style={styles.allocationBadge}>
            <Text style={styles.allocationBadgeText}>By Sector</Text>
          </View>
        </View>
        <Text style={styles.allocationSubtitle}>
          {sectorAllocation.length > 0
            ? `Diversification breakdown across ${sectorAllocation.length} sector${
                sectorAllocation.length === 1 ? '' : 's'
              }`
            : 'No sector breakdown available'}
        </Text>

        {sectorAllocation.length === 0 ? (
          <View style={styles.allocationEmpty}>
            <Text style={[styles.allocationEmptyTitle, { color: theme.textPrimary }]}>
              No Sector Allocations Yet
            </Text>
            <Text style={styles.allocationEmptySub}>
              Sync to enrich your portfolio with sector data
            </Text>
          </View>
        ) : (
          <>
            <View style={styles.donutWrapper}>
              <Pressable onPress={handleDonutPress} style={styles.donutTouchArea}>
                <View style={styles.donutStage}>
                  {donutSlices.map((slice) => {
                    const isSelected = selectedSector === slice.sector;
                    const isDimmed = selectedSector !== null && !isSelected;
                    return (
                      <Animated.View
                        key={slice.sector}
                        pointerEvents="none"
                        style={[
                          styles.donutLayer,
                          isSelected && { transform: [{ scale: activeSliceScale }] },
                          isDimmed && { opacity: dimmedOpacity },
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
                                  style={[
                                    styles.leftHalfFill,
                                    { backgroundColor: slice.color },
                                  ]}
                                />
                              </View>
                            </View>
                          </View>
                        ))}
                      </Animated.View>
                    );
                  })}

                  {/* Clockwise sweep-in reveal mask matching desktop Recharts animation */}
                  {!sweepDone && (
                    <View pointerEvents="none" style={styles.donutLayer}>
                      <View style={styles.rightHalfClip}>
                        <Animated.View
                          style={[
                            styles.arcRotator,
                            { transform: [{ rotate: rightMaskRotate }] },
                          ]}
                        >
                          <View
                            style={[
                              styles.rightMaskFill,
                              { backgroundColor: theme.cardBg },
                            ]}
                          />
                        </Animated.View>
                      </View>
                      <View style={styles.leftHalfClip}>
                        <Animated.View
                          style={[
                            styles.leftArcRotator,
                            { transform: [{ rotate: leftMaskRotate }] },
                          ]}
                        >
                          <View
                            style={[
                              styles.leftHalfFill,
                              { backgroundColor: theme.cardBg },
                            ]}
                          />
                        </Animated.View>
                      </View>
                    </View>
                  )}

                  {/* Center label cutout */}
                  <View
                    pointerEvents="none"
                    style={[
                      styles.donutCenter,
                      { backgroundColor: theme.cardBg },
                    ]}
                  >
                    <Text style={styles.allocationSummaryLabel} numberOfLines={1}>
                      {activeAllocation ? activeAllocation.sector : 'Portfolio Value'}
                    </Text>
                    <Text
                      style={[
                        styles.donutCenterValue,
                        { color: theme.textPrimary },
                      ]}
                      numberOfLines={1}
                    >
                      {activeAllocation
                        ? `${activeAllocation.percentage.toFixed(1)}%`
                        : `${currSym}${totalPortfolioValue.toLocaleString('en-US', {
                            minimumFractionDigits: 2,
                            maximumFractionDigits: 2,
                          })}`}
                    </Text>
                    {activeAllocation && (
                      <Text style={styles.allocationSummarySub}>
                        {currSym}
                        {activeAllocation.value.toLocaleString('en-US', {
                          minimumFractionDigits: 2,
                          maximumFractionDigits: 2,
                        })}
                      </Text>
                    )}
                  </View>
                </View>
              </Pressable>

              {activeAllocation && (
                <Animated.View
                  pointerEvents="none"
                  style={[
                    styles.donutTooltip,
                    {
                      opacity: selectAnim,
                      transform: [
                        {
                          translateY: selectAnim.interpolate({
                            inputRange: [0, 1],
                            outputRange: [4, 0],
                          }),
                        },
                      ],
                    },
                  ]}
                >
                  <Text style={styles.donutTooltipTitle}>{activeAllocation.sector}</Text>
                  <Text style={styles.donutTooltipValue}>
                    {currSym}
                    {activeAllocation.value.toLocaleString('en-US', {
                      minimumFractionDigits: 2,
                      maximumFractionDigits: 2,
                    })}
                  </Text>
                  <Text style={styles.donutTooltipPct}>
                    {activeAllocation.percentage.toFixed(1)}% of total
                  </Text>
                </Animated.View>
              )}
            </View>

            <View style={styles.allocationGrid}>
              {sectorAllocation.slice(0, 8).map((item) => {
                const isActive = selectedSector === item.sector;
                return (
                  <TouchableOpacity
                    key={item.sector}
                    activeOpacity={0.75}
                    onPress={() =>
                      setSelectedSector((prev) =>
                        prev === item.sector ? null : item.sector
                      )
                    }
                    style={[
                      styles.allocationLegendItem,
                      isActive && styles.allocationLegendItemActive,
                    ]}
                  >
                    <View style={styles.allocationLegendLeft}>
                      <View
                        style={[
                          styles.legendDot,
                          { backgroundColor: item.color },
                        ]}
                      />
                      <Text
                        style={[styles.allocationLegendName, { color: theme.textPrimary }]}
                        numberOfLines={1}
                      >
                        {item.sector}
                      </Text>
                    </View>
                    <Text style={[styles.allocationLegendPct, { color: theme.textPrimary }]}>
                      {item.percentage.toFixed(0)}%
                    </Text>
                  </TouchableOpacity>
                );
              })}
            </View>
          </>
        )}
      </View>

      {/* Recent Dividends */}
      <View
        style={[
          styles.recentCard,
          {
            backgroundColor: theme.cardBg,
            borderColor: theme.cardBorder,
            borderWidth: isSketch ? 2 : 1,
          },
        ]}
      >
        <View style={styles.cardHeaderRow}>
          <Text style={[styles.cardTitle, { color: theme.textPrimary }]}>
            Recent Dividends
          </Text>
          <TouchableOpacity onPress={() => onNavigateTab('calendar')}>
            <Text style={styles.seeAllText}>View Calendar</Text>
          </TouchableOpacity>
        </View>

        {recentDividends.map((div, i) => {
          const isForecast = div.status === 'EXPECTED' || div.status === 'FORECAST';
          return (
            <View key={i} style={styles.divRow}>
              <StockLogo ticker={div.ticker} size={36} />
              <View style={styles.divInfo}>
                <Text style={[styles.divTicker, { color: theme.textPrimary }]}>{formatTicker(div.ticker)}</Text>
                <Text style={styles.divName} numberOfLines={1}>
                  {div.company_name || formatTicker(div.ticker)}
                </Text>
              </View>
              <View style={styles.divAmountCol}>
                <Text style={[styles.divAmount, isForecast && styles.divAmountForecast]}>
                  +{getCurrencySymbol(div.currency || summary.account_currency)}{div.amount.toFixed(2)}
                </Text>
                <Text style={styles.divDate}>
                  {div.payment_date} {isForecast ? '• EST' : ''}
                </Text>
              </View>
            </View>
          );
        })}
      </View>
    </ScrollView>

      {/* Year picker */}
      <Modal
        visible={yearPickerOpen}
        transparent
        animationType="fade"
        onRequestClose={() => setYearPickerOpen(false)}
      >
        <Pressable style={styles.modalBackdrop} onPress={() => setYearPickerOpen(false)}>
          <View style={[styles.yearSheet, { backgroundColor: theme.cardBg, borderColor: theme.cardBorder }]}>
            {availableYears.map(y => (
              <TouchableOpacity
                key={y}
                onPress={() => {
                  setSelectedYear(y);
                  setYearPickerOpen(false);
                }}
                style={styles.yearOption}
              >
                <Text
                  style={[
                    styles.yearOptionText,
                    { color: theme.textPrimary },
                    y === selectedYear && styles.yearOptionTextActive,
                  ]}
                >
                  {y}{y > currentYear ? ' (est.)' : ''}
                </Text>
                {y === selectedYear && (
                  <MaterialCommunityIcons name="check" size={16} color={theme.accent} />
                )}
              </TouchableOpacity>
            ))}
          </View>
        </Pressable>
      </Modal>
    </>
  );
};

const styles = StyleSheet.create({
  container: {
    flex: 1,
  },
  content: {
    padding: 16,
    paddingBottom: 32,
  },
  heroCard: {
    backgroundColor: '#0f172a',
    borderRadius: 20,
    padding: 20,
    marginBottom: 16,
    elevation: 4,
    shadowColor: '#000',
    shadowOffset: { width: 0, height: 4 },
    shadowOpacity: 0.15,
    shadowRadius: 8,
  },
  heroLabel: {
    color: '#94a3b8',
    fontSize: 12,
    fontWeight: '600',
    textTransform: 'uppercase',
    letterSpacing: 0.5,
  },
  heroValue: {
    color: '#ffffff',
    fontSize: 32,
    fontWeight: '800',
    marginVertical: 4,
    letterSpacing: -0.5,
  },
  heroReturnRow: {
    flexDirection: 'row',
    alignItems: 'center',
    marginBottom: 16,
  },
  pnlPill: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: 4,
    paddingHorizontal: 8,
    paddingVertical: 4,
    borderRadius: 8,
  },
  pnlPillPositive: {
    backgroundColor: '#064e3b',
  },
  pnlPillNegative: {
    backgroundColor: '#7f1d1d',
  },
  pnlText: {
    fontSize: 13,
    fontWeight: '700',
  },
  pnlTextPositive: {
    color: '#34d399',
  },
  pnlTextNegative: {
    color: '#f87171',
  },
  heroFooter: {
    flexDirection: 'row',
    borderTopWidth: 1,
    borderTopColor: '#1e293b',
    paddingTop: 14,
    justifyContent: 'space-between',
  },
  heroFooterCol: {
    flex: 1,
  },
  footerLabel: {
    color: '#64748b',
    fontSize: 11,
    fontWeight: '500',
  },
  footerValue: {
    color: '#e2e8f0',
    fontSize: 14,
    fontWeight: '700',
    marginTop: 2,
  },
  gridRow: {
    flexDirection: 'row',
    gap: 12,
    marginBottom: 12,
  },
  statCard: {
    flex: 1,
    borderRadius: 16,
    padding: 14,
    elevation: 2,
    shadowColor: '#000',
    shadowOffset: { width: 0, height: 1 },
    shadowOpacity: 0.05,
    shadowRadius: 3,
  },
  statLabel: {
    color: '#64748b',
    fontSize: 11,
    fontWeight: '600',
  },
  statValue: {
    fontSize: 20,
    fontWeight: '800',
    marginVertical: 4,
  },
  statSub: {
    color: '#94a3b8',
    fontSize: 11,
  },
  chartCard: {
    borderRadius: 16,
    padding: 16,
    marginBottom: 16,
    elevation: 2,
    shadowColor: '#000',
    shadowOffset: { width: 0, height: 1 },
    shadowOpacity: 0.05,
    shadowRadius: 3,
  },
  cardHeaderRow: {
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'space-between',
    marginBottom: 16,
  },
  cardTitle: {
    fontSize: 16,
    fontWeight: '800',
  },
  legendRow: {
    flexDirection: 'row',
    gap: 12,
    marginTop: 4,
  },
  legendItem: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: 4,
  },
  legendDot: {
    width: 8,
    height: 8,
    borderRadius: 4,
  },
  legendText: {
    fontSize: 10,
    color: '#64748b',
    fontWeight: '600',
  },
  yearButton: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: 4,
    backgroundColor: '#eff6ff',
    paddingHorizontal: 8,
    paddingVertical: 4,
    borderRadius: 6,
  },
  yearButtonText: {
    fontSize: 12,
    fontWeight: '700',
    color: '#2563eb',
  },
  modalBackdrop: {
    flex: 1,
    backgroundColor: 'rgba(15, 23, 42, 0.45)',
    alignItems: 'center',
    paddingTop: 120,
  },
  yearSheet: {
    width: 200,
    borderRadius: 14,
    borderWidth: 1,
    paddingVertical: 6,
    elevation: 8,
  },
  yearOption: {
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'space-between',
    paddingVertical: 12,
    paddingHorizontal: 16,
  },
  yearOptionText: {
    fontSize: 15,
    fontWeight: '600',
  },
  yearOptionTextActive: {
    fontWeight: '800',
  },
  barsContainer: {
    flexDirection: 'row',
    height: 120,
    alignItems: 'flex-end',
    justifyContent: 'space-between',
  },
  barCol: {
    flex: 1,
    alignItems: 'center',
  },
  barTrack: {
    width: 14,
    height: 100,
    backgroundColor: '#f1f5f9',
    borderRadius: 4,
    justifyContent: 'flex-end',
    overflow: 'hidden',
  },
  barFill: {
    width: '100%',
  },
  barLabel: {
    fontSize: 9,
    color: '#94a3b8',
    marginTop: 6,
    fontWeight: '600',
  },
  allocationHeaderRow: {
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'space-between',
    marginBottom: 4,
  },
  allocationTitleRow: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: 6,
  },
  allocationBadge: {
    backgroundColor: '#f1f5f9',
    paddingHorizontal: 10,
    paddingVertical: 4,
    borderRadius: 999,
  },
  allocationBadgeText: {
    fontSize: 11,
    fontWeight: '700',
    color: '#475569',
  },
  allocationSubtitle: {
    fontSize: 12,
    color: '#64748b',
    marginBottom: 14,
  },
  allocationEmpty: {
    padding: 20,
    borderRadius: 12,
    borderWidth: 1,
    borderStyle: 'dashed',
    borderColor: '#cbd5e1',
    alignItems: 'center',
  },
  allocationEmptyTitle: {
    fontSize: 14,
    fontWeight: '700',
  },
  allocationEmptySub: {
    fontSize: 12,
    color: '#64748b',
    marginTop: 4,
    textAlign: 'center',
  },
  allocationSummaryLabel: {
    fontSize: 10,
    fontWeight: '700',
    color: '#94a3b8',
    textTransform: 'uppercase',
    letterSpacing: 0.6,
    maxWidth: DONUT_INNER - 20,
    textAlign: 'center',
  },
  allocationSummarySub: {
    fontSize: 11,
    fontWeight: '700',
    color: '#059669',
    marginTop: 2,
  },
  donutWrapper: {
    alignItems: 'center',
    justifyContent: 'center',
    marginVertical: 8,
    position: 'relative',
  },
  donutTouchArea: {
    margin: 6,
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
    alignItems: 'center',
    justifyContent: 'center',
    paddingHorizontal: 8,
  },
  donutCenterValue: {
    fontSize: 18,
    fontWeight: '800',
    marginTop: 2,
  },
  donutTooltip: {
    position: 'absolute',
    top: -4,
    backgroundColor: 'rgba(15, 23, 42, 0.96)',
    borderWidth: 1,
    borderColor: '#334155',
    borderRadius: 12,
    paddingHorizontal: 12,
    paddingVertical: 8,
    alignItems: 'center',
    elevation: 6,
    shadowColor: '#000',
    shadowOffset: { width: 0, height: 3 },
    shadowOpacity: 0.2,
    shadowRadius: 6,
  },
  donutTooltipTitle: {
    color: '#ffffff',
    fontSize: 12,
    fontWeight: '700',
  },
  donutTooltipValue: {
    color: '#34d399',
    fontSize: 13,
    fontWeight: '800',
    marginTop: 2,
  },
  donutTooltipPct: {
    color: '#94a3b8',
    fontSize: 10,
    marginTop: 1,
  },
  allocationGrid: {
    flexDirection: 'row',
    flexWrap: 'wrap',
    gap: 6,
    paddingTop: 10,
    borderTopWidth: 1,
    borderTopColor: '#f1f5f9',
  },
  allocationLegendItem: {
    width: '48.5%',
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'space-between',
    paddingHorizontal: 8,
    paddingVertical: 6,
    borderRadius: 10,
  },
  allocationLegendItemActive: {
    backgroundColor: '#f1f5f9',
  },
  allocationLegendLeft: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: 6,
    flex: 1,
    marginRight: 4,
  },
  allocationLegendName: {
    fontSize: 12,
    fontWeight: '600',
    flexShrink: 1,
  },
  allocationLegendPct: {
    fontSize: 12,
    fontWeight: '800',
  },
  recentCard: {
    borderRadius: 16,
    padding: 16,
    elevation: 2,
    shadowColor: '#000',
    shadowOffset: { width: 0, height: 1 },
    shadowOpacity: 0.05,
    shadowRadius: 3,
  },
  seeAllText: {
    fontSize: 12,
    fontWeight: '700',
    color: '#2563eb',
  },
  divRow: {
    flexDirection: 'row',
    alignItems: 'center',
    paddingVertical: 10,
    borderBottomWidth: 1,
    borderBottomColor: '#f1f5f9',
  },
  divInfo: {
    flex: 1,
    marginLeft: 12,
  },
  divTicker: {
    fontSize: 14,
    fontWeight: '800',
  },
  divName: {
    fontSize: 11,
    color: '#64748b',
    marginTop: 1,
  },
  divAmountCol: {
    alignItems: 'flex-end',
  },
  divAmount: {
    fontSize: 14,
    fontWeight: '800',
    color: '#059669',
  },
  divAmountForecast: {
    color: '#2563eb',
  },
  divDate: {
    fontSize: 10,
    color: '#94a3b8',
    marginTop: 2,
  },
  emptyContainer: {
    flexGrow: 1,
    justifyContent: 'center',
    alignItems: 'center',
    padding: 24,
  },
  emptyCard: {
    borderRadius: 24,
    padding: 24,
    alignItems: 'center',
    elevation: 2,
    shadowColor: '#000',
    shadowOffset: { width: 0, height: 2 },
    shadowOpacity: 0.05,
    shadowRadius: 4,
  },
  emptyTitle: {
    fontSize: 20,
    fontWeight: '800',
    marginVertical: 12,
  },
  emptyText: {
    fontSize: 14,
    color: '#64748b',
    textAlign: 'center',
    lineHeight: 20,
    marginBottom: 20,
  },
  emptyButton: {
    paddingHorizontal: 24,
    paddingVertical: 12,
    borderRadius: 12,
  },
  emptyButtonText: {
    color: '#ffffff',
    fontSize: 14,
    fontWeight: '700',
  },
  sketchBorder: {
    borderWidth: 1,
    borderColor: '#18181b',
  },
});

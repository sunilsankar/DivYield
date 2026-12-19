import { MaterialCommunityIcons } from '@expo/vector-icons';
import React, { useMemo, useState } from 'react';
import {
  Alert,
  Modal,
  Pressable,
  ScrollView,
  Share,
  StyleSheet,
  Text,
  TouchableOpacity,
  View,
} from 'react-native';
import { useTheme } from '../../context/ThemeContext';
import { DividendEvent, Holding, PortfolioSummary, Transaction } from '../../types';
import { formatTicker } from '../common/StockLogo';

interface ReportsViewProps {
  summary: PortfolioSummary;
  holdings: Holding[];
  dividends: DividendEvent[];
  transactions: Transaction[];
}

const SHORT_MONTHS = [
  'Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun',
  'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec',
];
const FULL_MONTHS = [
  'January', 'February', 'March', 'April', 'May', 'June',
  'July', 'August', 'September', 'October', 'November', 'December',
];
const GROUP_COLORS = [
  '#6366f1',
  '#8b5cf6',
  '#ec4899',
  '#f59e0b',
  '#10b981',
  '#3b82f6',
  '#ef4444',
  '#14b8a6',
  '#f97316',
  '#a855f7',
];

function getCurrencySymbol(code?: string): string {
  switch ((code || 'EUR').toUpperCase()) {
    case 'USD':
      return '$';
    case 'GBP':
      return '£';
    case 'GBX':
      return 'p';
    case 'EUR':
      return '€';
    default:
      return `${code} `;
  }
}

function getRegion(ticker: string): string {
  const normalized = ticker.toUpperCase();
  if (
    normalized.endsWith('_US_EQ') ||
    normalized.includes('.US') ||
    (!normalized.includes('_') &&
      !normalized.includes('.') &&
      normalized.length <= 5 &&
      !normalized.endsWith('L') &&
      !normalized.endsWith('D') &&
      !normalized.endsWith('A'))
  ) {
    return 'United States';
  }
  if (normalized.endsWith('_NL_EQ') || normalized.includes('.AS') || normalized.endsWith('A')) {
    return 'Netherlands & Euronext';
  }
  if (normalized.endsWith('_GB_EQ') || normalized.includes('.L') || normalized.endsWith('L')) {
    return 'United Kingdom';
  }
  if (
    normalized.endsWith('_DE_EQ') ||
    normalized.includes('.DE') ||
    normalized.endsWith('D') ||
    normalized.includes('.XETRA')
  ) {
    return 'Germany & DAX';
  }
  return 'International / Other';
}

function formatYoyPct(current: number, previous: number): string {
  if (previous <= 0) return current > 0 ? 'New' : '—';
  const pct = ((current - previous) / previous) * 100;
  return `${pct >= 0 ? '+' : ''}${pct.toFixed(1)}%`;
}

function csvEscape(value: string | number | null | undefined): string {
  if (value === null || value === undefined) return '';
  const str = String(value);
  if (str.includes(',') || str.includes('"') || str.includes('\n')) {
    return `"${str.replace(/"/g, '""')}"`;
  }
  return str;
}

export const ReportsView: React.FC<ReportsViewProps> = ({
  summary,
  holdings,
  dividends,
  transactions,
}) => {
  const { theme, isSketch } = useTheme();
  const currSym = getCurrencySymbol(summary.account_currency);
  const currentYear = new Date().getFullYear();
  const currentMonth = new Date().getMonth() + 1;

  const availablePeriods = useMemo(() => {
    const yearsSet = new Set<number>([currentYear]);
    const monthsSet = new Set<string>();
    for (const d of dividends) {
      const date = (d.payment_date || '').slice(0, 10);
      const y = parseInt(date.slice(0, 4), 10);
      if (!isNaN(y) && y > 2000) {
        yearsSet.add(y);
        if (date.length >= 7) monthsSet.add(date.slice(0, 7));
      }
    }
    for (const t of transactions) {
      const date = (t.date || '').slice(0, 10);
      const y = parseInt(date.slice(0, 4), 10);
      if (!isNaN(y) && y > 2000) {
        yearsSet.add(y);
        if (date.length >= 7) monthsSet.add(date.slice(0, 7));
      }
    }
    return {
      years: Array.from(yearsSet).sort((a, b) => b - a),
      monthsSet,
    };
  }, [dividends, transactions, currentYear]);

  const [mode, setMode] = useState<'monthly' | 'yearly'>('monthly');
  const [year, setYear] = useState<number>(availablePeriods.years[0] ?? currentYear);
  const [month, setMonth] = useState<number>(currentMonth);
  const [detailed, setDetailed] = useState(false);
  const [yearPickerOpen, setYearPickerOpen] = useState(false);
  const [monthPickerOpen, setMonthPickerOpen] = useState(false);

  const monthsForYear = useMemo(() => {
    const prefix = `${year}-`;
    const list: number[] = [];
    for (const key of availablePeriods.monthsSet) {
      if (key.startsWith(prefix)) {
        const m = parseInt(key.slice(5, 7), 10);
        if (!isNaN(m) && m >= 1 && m <= 12) list.push(m);
      }
    }
    if (year === currentYear && !list.includes(currentMonth)) {
      list.push(currentMonth);
    }
    if (list.length === 0) {
      for (let m = 12; m >= 1; m--) list.push(m);
    }
    return Array.from(new Set(list)).sort((a, b) => b - a);
  }, [availablePeriods.monthsSet, year, currentYear, currentMonth]);

  const activeMonth = useMemo(() => {
    if (mode !== 'monthly') return undefined;
    return monthsForYear.includes(month) ? month : monthsForYear[0] ?? currentMonth;
  }, [mode, monthsForYear, month, currentMonth]);

  const periodPrefix = useMemo(() => {
    if (activeMonth !== undefined) {
      return `${year}-${String(activeMonth).padStart(2, '0')}`;
    }
    return `${year}-`;
  }, [year, activeMonth]);

  const periodLabel = activeMonth
    ? `${FULL_MONTHS[activeMonth - 1]} ${year}`
    : `${year} Annual`;
  const scopeLabel = activeMonth ? `${SHORT_MONTHS[activeMonth - 1]} ${year}` : String(year);

  const periodDividends = useMemo(
    () =>
      dividends
        .filter((d) => (d.payment_date || '').startsWith(periodPrefix))
        .sort((a, b) => (b.payment_date || '').localeCompare(a.payment_date || '')),
    [dividends, periodPrefix]
  );

  const periodTransactions = useMemo(
    () =>
      transactions
        .filter((t) => (t.date || '').startsWith(periodPrefix))
        .sort((a, b) => (b.date || '').localeCompare(a.date || '')),
    [transactions, periodPrefix]
  );

  // Financial summary metrics for selected month or year
  const periodSummary = useMemo(() => {
    let dividendsReceived = 0;
    let interestReceived = 0;
    let deposits = 0;
    let withdrawals = 0;
    let buys = 0;
    let sells = 0;
    let fees = 0;

    for (const d of periodDividends) {
      if (d.status === 'RECEIVED') dividendsReceived += d.amount || 0;
    }

    for (const t of periodTransactions) {
      const amt = Math.abs(t.total_amount || 0);
      const notes = (t.notes || '').toUpperCase();
      if (t.type === 'BUY') buys += amt;
      else if (t.type === 'SELL') sells += amt;
      else if (t.type === 'INTEREST') interestReceived += amt;
      else if (t.type === 'CASH') {
        if (notes.includes('WITHDRAW')) withdrawals += amt;
        else if (notes.includes('FEE')) fees += amt;
        else deposits += amt;
      }
    }

    const holdingsValue = holdings.reduce((acc, h) => acc + (h.market_value || 0), 0);
    return {
      valueAtEnd:
        summary.total_value > 0
          ? summary.total_value
          : holdingsValue + (summary.free_cash || 0),
      dividendsReceived,
      interestReceived,
      deposits,
      withdrawals,
      buys,
      sells,
      fees,
    };
  }, [periodDividends, periodTransactions, holdings, summary.total_value]);

  // Diversification (by sector, country, holding, HHI, Top-5)
  const diversification = useMemo(() => {
    const active = holdings.filter((h) => (h.market_value || 0) > 0);
    const total = active.reduce((acc, h) => acc + (h.market_value || 0), 0);

    const groupBy = (keyFn: (h: Holding) => string) => {
      const map = new Map<string, { value: number; tickers: string[] }>();
      for (const h of active) {
        const key = keyFn(h);
        if (!map.has(key)) map.set(key, { value: 0, tickers: [] });
        const entry = map.get(key)!;
        entry.value += h.market_value || 0;
        entry.tickers.push(formatTicker(h.ticker));
      }
      return Array.from(map.entries())
        .map(([name, d]) => ({
          name,
          value: d.value,
          weight: total > 0 ? (d.value / total) * 100 : 0,
          holdings: d.tickers,
        }))
        .sort((a, b) => b.value - a.value);
    };

    const bySector = groupBy((h) =>
      h.sector && h.sector.trim().length > 0 ? h.sector.trim() : 'Other'
    );
    const byCountry = groupBy((h) => getRegion(h.ticker));

    const sortedHoldings = [...active]
      .sort((a, b) => (b.market_value || 0) - (a.market_value || 0))
      .map((h) => ({
        ticker: formatTicker(h.ticker),
        name: h.name || formatTicker(h.ticker),
        sector: h.sector && h.sector.trim().length > 0 ? h.sector.trim() : 'Other',
        quantity: h.quantity,
        price: h.current_price,
        marketValue: h.market_value,
        weightPct: total > 0 ? ((h.market_value || 0) / total) * 100 : 0,
      }));

    let top5Weight = 0;
    let hhi = 0;
    sortedHoldings.forEach((h, i) => {
      if (i < 5) top5Weight += h.weightPct;
      hhi += h.weightPct * h.weightPct;
    });

    return {
      total,
      holdingCount: active.length,
      top5Weight,
      hhi,
      bySector,
      byCountry,
      byHolding: sortedHoldings,
    };
  }, [holdings]);

  // All-years dividend calendar matrix + annual received totals
  const historyMatrix = useMemo(() => {
    const map = new Map<
      number,
      {
        months: Array<{ received: number; expected: number; total: number }>;
        annualReceived: number;
        annualTotal: number;
        payoutCount: number;
        payers: Map<string, number>;
      }
    >();

    for (const d of dividends) {
      const date = (d.payment_date || '').slice(0, 10);
      const y = parseInt(date.slice(0, 4), 10);
      const m = parseInt(date.slice(5, 7), 10);
      if (isNaN(y) || isNaN(m) || m < 1 || m > 12) continue;

      if (!map.has(y)) {
        map.set(y, {
          months: Array.from({ length: 12 }, () => ({ received: 0, expected: 0, total: 0 })),
          annualReceived: 0,
          annualTotal: 0,
          payoutCount: 0,
          payers: new Map(),
        });
      }
      const row = map.get(y)!;
      const amt = d.amount || 0;
      const cell = row.months[m - 1];
      if (d.status === 'RECEIVED') {
        cell.received += amt;
        row.annualReceived += amt;
        row.payoutCount += 1;
        const t = formatTicker(d.ticker);
        row.payers.set(t, (row.payers.get(t) || 0) + amt);
      } else {
        cell.expected += amt;
      }
      cell.total += amt;
      row.annualTotal += amt;
    }

    return Array.from(map.entries())
      .sort((a, b) => b[0] - a[0])
      .map(([y, data]) => ({
        year: y,
        months: data.months,
        annualReceived: data.annualReceived,
        annualTotal: data.annualTotal,
        payoutCount: data.payoutCount,
        activeMonths: data.months.filter((m) => m.received > 0).length,
        topPayers: Array.from(data.payers.entries())
          .sort((a, b) => b[1] - a[1])
          .slice(0, 3)
          .map(([t]) => t),
      }));
  }, [dividends]);

  const { streamPoints, momRows, momTotals } = useMemo(() => {
    const yearRow = historyMatrix.find((r) => r.year === year);
    const prevRow = historyMatrix.find((r) => r.year === year - 1);

    const points = SHORT_MONTHS.map((label, idx) => {
      const cell = yearRow?.months[idx] ?? { received: 0, expected: 0, total: 0 };
      const prevCell = prevRow?.months[idx] ?? { received: 0, expected: 0, total: 0 };
      return {
        monthIndex: idx,
        label,
        received: cell.received,
        expected: cell.expected,
        total: cell.total,
        prevReceived: prevCell.received,
      };
    });

    const rowsAll = points.map((p, idx) => {
      const prevMonthTotal = idx > 0 ? points[idx - 1].total : null;
      const delta = prevMonthTotal !== null ? p.total - prevMonthTotal : null;
      let momPct = '—';
      if (prevMonthTotal !== null && prevMonthTotal > 0) {
        const pct = ((p.total - prevMonthTotal) / prevMonthTotal) * 100;
        momPct = `${pct >= 0 ? '+' : ''}${pct.toFixed(1)}%`;
      } else if (prevMonthTotal !== null && p.total > 0) {
        momPct = 'New';
      }
      return {
        ...p,
        delta,
        momPct,
        yoyPct: formatYoyPct(p.received, p.prevReceived),
      };
    });

    const visibleRows = activeMonth ? [rowsAll[activeMonth - 1]].filter(Boolean) : rowsAll;
    const totalReceived = visibleRows.reduce((s, r) => s + r.received, 0);
    const totalExpected = visibleRows.reduce((s, r) => s + r.expected, 0);
    const grandTotal = totalReceived + totalExpected;
    const prevYearReceived = prevRow?.annualReceived ?? 0;

    return {
      streamPoints: activeMonth ? [points[activeMonth - 1]].filter(Boolean) : points,
      momRows: visibleRows,
      momTotals: {
        totalReceived,
        totalExpected,
        grandTotal,
        yoyPct: formatYoyPct(totalReceived, prevYearReceived),
      },
    };
  }, [historyMatrix, year, activeMonth]);

  const maxStream = useMemo(
    () => Math.max(1, ...streamPoints.map((p) => p.total)),
    [streamPoints]
  );

  const previousYears = useMemo(
    () => historyMatrix.filter((r) => r.year < year),
    [historyMatrix, year]
  );

  const money = (v: number) => `${currSym}${v.toFixed(2)}`;

  const handleExportCsv = async () => {
    try {
      const lines: string[] = [];
      lines.push(`=== DIVYIELD REPORT (${periodLabel}) ===`);
      lines.push('Metric,Value,Currency');
      lines.push(`Value at period end,${periodSummary.valueAtEnd.toFixed(2)},${summary.account_currency}`);
      lines.push(`Dividends received,${periodSummary.dividendsReceived.toFixed(2)},${summary.account_currency}`);
      lines.push(`Interest received,${periodSummary.interestReceived.toFixed(2)},${summary.account_currency}`);
      lines.push(`Deposits,${periodSummary.deposits.toFixed(2)},${summary.account_currency}`);
      lines.push(`Withdrawals,${periodSummary.withdrawals.toFixed(2)},${summary.account_currency}`);
      lines.push(`Buys,${periodSummary.buys.toFixed(2)},${summary.account_currency}`);
      lines.push(`Sells,${periodSummary.sells.toFixed(2)},${summary.account_currency}`);
      lines.push(`Fees,${periodSummary.fees.toFixed(2)},${summary.account_currency}`);
      lines.push('');

      lines.push(`=== MONTH-ON-MONTH DIVIDEND REPORT (${scopeLabel}) ===`);
      lines.push('Month,Received,Forecast,Total,YoY');
      for (const r of momRows) {
        lines.push(`${r.label},${r.received.toFixed(2)},${r.expected.toFixed(2)},${r.total.toFixed(2)},${r.yoyPct}`);
      }
      lines.push('');

      lines.push('=== PORTFOLIO ALLOCATION BY HOLDING ===');
      lines.push('Ticker,Name,Sector,Quantity,Price,MarketValue,Weight(%)');
      for (const h of diversification.byHolding) {
        lines.push([
          csvEscape(h.ticker),
          csvEscape(h.name),
          csvEscape(h.sector),
          h.quantity.toFixed(4),
          h.price.toFixed(2),
          h.marketValue.toFixed(2),
          h.weightPct.toFixed(2),
        ].join(','));
      }
      lines.push('');

      lines.push(`=== PERIOD DIVIDENDS (${periodLabel}) ===`);
      lines.push('Date,Ticker,Amount,Status');
      for (const d of periodDividends) {
        lines.push(`${csvEscape(d.payment_date)},${csvEscape(formatTicker(d.ticker))},${(d.amount || 0).toFixed(2)},${d.status}`);
      }

      await Share.share({
        title: `divyield-report-${activeMonth ? `${year}-${String(activeMonth).padStart(2, '0')}` : year}.csv`,
        message: lines.join('\n'),
      });
    } catch (err: any) {
      Alert.alert('Export Error', err.message || 'Failed to share CSV report');
    }
  };

  const handleShareSummary = async () => {
    try {
      const topSectors = diversification.bySector
        .slice(0, 5)
        .map((s) => `- ${s.name}: ${money(s.value)} (${s.weight.toFixed(1)}%)`)
        .join('\n');
      const text = [
        `DivYield ${periodLabel} Statement`,
        `Portfolio Value: ${money(periodSummary.valueAtEnd)}`,
        `Dividends Received: ${money(periodSummary.dividendsReceived)}`,
        `Interest Received: ${money(periodSummary.interestReceived)}`,
        `Deposits: ${money(periodSummary.deposits)} | Withdrawals: ${money(periodSummary.withdrawals)}`,
        `Buys: ${money(periodSummary.buys)} | Sells: ${money(periodSummary.sells)}`,
        '',
        `Top Sectors (${diversification.holdingCount} holdings, HHI ${diversification.hhi.toFixed(0)}):`,
        topSectors || '- No sector data',
      ].join('\n');

      await Share.share({
        title: `DivYield Report - ${periodLabel}`,
        message: text,
      });
    } catch (err: any) {
      Alert.alert('Share Error', err.message || 'Failed to share statement');
    }
  };

  const statCards = [
    { label: 'Value at end', value: money(periodSummary.valueAtEnd) },
    { label: 'Dividends', value: money(periodSummary.dividendsReceived), accent: '#059669' },
    { label: 'Interest', value: money(periodSummary.interestReceived) },
    { label: 'Deposits', value: money(periodSummary.deposits) },
    { label: 'Withdrawals', value: money(periodSummary.withdrawals) },
    { label: 'Buys', value: money(periodSummary.buys) },
    { label: 'Sells', value: money(periodSummary.sells) },
    { label: 'Fees', value: money(periodSummary.fees) },
  ];

  const cardStyle = [
    styles.card,
    {
      backgroundColor: theme.cardBg,
      borderColor: theme.cardBorder,
      borderWidth: isSketch ? 2 : 1,
    },
  ];

  return (
    <>
      <ScrollView
        style={[styles.container, { backgroundColor: theme.background }]}
        contentContainerStyle={styles.content}
      >
        {/* Header */}
        <View style={styles.header}>
          <View style={styles.headerTitleRow}>
            <Text style={[styles.pageTitle, { color: theme.textPrimary }]}>Reporting</Text>
            <MaterialCommunityIcons name="file-chart" size={20} color={theme.accent} />
          </View>
          <Text style={styles.pageSubtitle}>
            Monthly and yearly portfolio statements with diversification and dividend history.
          </Text>
          <View style={styles.exportRow}>
            <TouchableOpacity
              style={[styles.secondaryBtn, { borderColor: theme.cardBorder, backgroundColor: theme.cardBg }]}
              onPress={handleExportCsv}
              activeOpacity={0.75}
            >
              <MaterialCommunityIcons name="download" size={16} color={theme.textPrimary} />
              <Text style={[styles.secondaryBtnText, { color: theme.textPrimary }]}>Export CSV</Text>
            </TouchableOpacity>
            <TouchableOpacity
              style={[styles.primaryBtn, { backgroundColor: theme.accent }]}
              onPress={handleShareSummary}
              activeOpacity={0.8}
            >
              <MaterialCommunityIcons name="share-variant" size={16} color="#ffffff" />
              <Text style={styles.primaryBtnText}>Share Statement</Text>
            </TouchableOpacity>
          </View>
        </View>

        {/* Period & Mode Selector */}
        <View style={cardStyle}>
          <View style={styles.controlsRow}>
            <View style={[styles.segment, { borderColor: theme.cardBorder }]}>
              {(['monthly', 'yearly'] as const).map((m) => (
                <TouchableOpacity
                  key={m}
                  onPress={() => setMode(m)}
                  style={[
                    styles.segmentBtn,
                    mode === m && { backgroundColor: theme.accent },
                  ]}
                >
                  <Text style={[styles.segmentText, mode === m && styles.segmentTextActive]}>
                    {m === 'monthly' ? 'Monthly' : 'Yearly'}
                  </Text>
                </TouchableOpacity>
              ))}
            </View>

            <TouchableOpacity
              onPress={() => setYearPickerOpen(true)}
              style={[styles.pickerBtn, { borderColor: theme.cardBorder, backgroundColor: theme.background }]}
            >
              <Text style={[styles.pickerText, { color: theme.textPrimary }]}>{year}</Text>
              <MaterialCommunityIcons name="chevron-down" size={16} color="#64748b" />
            </TouchableOpacity>

            {mode === 'monthly' && activeMonth !== undefined && (
              <TouchableOpacity
                onPress={() => setMonthPickerOpen(true)}
                style={[styles.pickerBtn, { borderColor: theme.cardBorder, backgroundColor: theme.background }]}
              >
                <Text style={[styles.pickerText, { color: theme.textPrimary }]}>
                  {FULL_MONTHS[activeMonth - 1]}
                </Text>
                <MaterialCommunityIcons name="chevron-down" size={16} color="#64748b" />
              </TouchableOpacity>
            )}
          </View>

          <View style={styles.summaryDetailedRow}>
            <View style={styles.periodBadges}>
              <View style={[styles.badge, { backgroundColor: theme.accent }]}>
                <Text style={styles.badgeTextWhite}>{periodLabel}</Text>
              </View>
              <Text style={styles.modeHint}>
                {detailed
                  ? `${diversification.holdingCount} holdings · ${periodTransactions.length} txs · ${periodDividends.length} divs`
                  : 'Summary view'}
              </Text>
            </View>

            <View style={[styles.segment, { borderColor: theme.cardBorder }]}>
              {[
                { key: false, label: 'Summary' },
                { key: true, label: 'Detailed' },
              ].map((opt) => (
                <TouchableOpacity
                  key={opt.label}
                  onPress={() => setDetailed(opt.key)}
                  style={[
                    styles.segmentBtn,
                    detailed === opt.key && styles.segmentBtnDark,
                  ]}
                >
                  <Text style={[styles.segmentText, detailed === opt.key && styles.segmentTextActive]}>
                    {opt.label}
                  </Text>
                </TouchableOpacity>
              ))}
            </View>
          </View>
        </View>

        {/* Stat Cards (2x4 grid) */}
        <View style={styles.statGrid}>
          {statCards.map((s) => (
            <View
              key={s.label}
              style={[
                styles.statCard,
                {
                  backgroundColor: theme.cardBg,
                  borderColor: theme.cardBorder,
                  borderWidth: isSketch ? 2 : 1,
                },
              ]}
            >
              <Text style={styles.statLabel}>{s.label}</Text>
              <Text style={[styles.statValue, { color: s.accent || theme.textPrimary }]}>
                {s.value}
              </Text>
            </View>
          ))}
        </View>

        {/* Diversification Metrics */}
        <View style={cardStyle}>
          <Text style={[styles.cardTitle, { color: theme.textPrimary }]}>Diversification Metrics</Text>
          <View style={styles.metricsRow}>
            <View style={styles.metricItem}>
              <Text style={styles.statLabel}>Holdings</Text>
              <Text style={[styles.metricValue, { color: theme.textPrimary }]}>
                {diversification.holdingCount}
              </Text>
            </View>
            <View style={styles.metricItem}>
              <Text style={styles.statLabel}>Top-5 Weight</Text>
              <Text style={[styles.metricValue, { color: theme.textPrimary }]}>
                {diversification.top5Weight.toFixed(1)}%
              </Text>
            </View>
            <View style={styles.metricItem}>
              <Text style={styles.statLabel}>HHI</Text>
              <Text style={[styles.metricValue, { color: theme.textPrimary }]}>
                {diversification.hhi.toFixed(0)}
              </Text>
            </View>
          </View>
        </View>

        {/* Portfolio Allocation by Sector & Country */}
        {[
          { title: 'Portfolio Allocation by Sector', groups: diversification.bySector },
          { title: 'Portfolio Allocation by Country', groups: diversification.byCountry },
        ].map((section) => (
          <View key={section.title} style={cardStyle}>
            <Text style={[styles.cardTitle, { color: theme.textPrimary }]}>{section.title}</Text>
            {section.groups.length === 0 ? (
              <Text style={styles.emptySmall}>No allocation data available.</Text>
            ) : (
              section.groups.map((g, idx) => (
                <View key={g.name} style={styles.allocRow}>
                  <View style={styles.allocTop}>
                    <View style={styles.allocLeft}>
                      <View
                        style={[
                          styles.dot,
                          { backgroundColor: GROUP_COLORS[idx % GROUP_COLORS.length] },
                        ]}
                      />
                      <Text style={[styles.allocName, { color: theme.textPrimary }]} numberOfLines={1}>
                        {g.name}
                      </Text>
                    </View>
                    <Text style={[styles.allocRight, { color: theme.textPrimary }]}>
                      {money(g.value)} · {g.weight.toFixed(1)}%
                    </Text>
                  </View>
                  <View style={styles.allocTrack}>
                    <View
                      style={[
                        styles.allocFill,
                        {
                          width: `${Math.min(100, Math.max(3, g.weight))}%`,
                          backgroundColor: GROUP_COLORS[idx % GROUP_COLORS.length],
                        },
                      ]}
                    />
                  </View>
                </View>
              ))
            )}
          </View>
        ))}

        {/* Monthly Dividend Stream */}
        <View style={cardStyle}>
          <View style={styles.cardHeaderRow}>
            <Text style={[styles.cardTitle, { color: theme.textPrimary }]}>
              Monthly Dividend Stream ({scopeLabel})
            </Text>
          </View>
          <View style={styles.streamTotals}>
            <Text style={styles.streamText}>
              Received: <Text style={styles.streamRec}>{money(momTotals.totalReceived)}</Text>
            </Text>
            {momTotals.totalExpected > 0 && (
              <Text style={styles.streamText}>
                Forecast: <Text style={styles.streamExp}>{money(momTotals.totalExpected)}</Text>
              </Text>
            )}
          </View>

          <View style={styles.barsContainer}>
            {streamPoints.map((p) => {
              const recPct = maxStream > 0 ? (p.received / maxStream) * 100 : 0;
              const expPct = maxStream > 0 ? (p.expected / maxStream) * 100 : 0;
              return (
                <View key={p.monthIndex} style={styles.barCol}>
                  <View style={styles.barTrack}>
                    {expPct > 0 && (
                      <View
                        style={[
                          styles.barFill,
                          {
                            height: `${Math.min(100, Math.max(4, expPct))}%`,
                            backgroundColor: '#6366f1',
                          },
                        ]}
                      />
                    )}
                    {recPct > 0 && (
                      <View
                        style={[
                          styles.barFill,
                          {
                            height: `${Math.min(100, Math.max(4, recPct))}%`,
                            backgroundColor: '#10b981',
                          },
                        ]}
                      />
                    )}
                  </View>
                  <Text style={styles.barLabel}>
                    {activeMonth ? `${p.label} ${year}` : p.label}
                  </Text>
                </View>
              );
            })}
          </View>
        </View>

        {/* Month-on-Month Dividend Report */}
        <View style={cardStyle}>
          <Text style={[styles.cardTitle, { color: theme.textPrimary }]}>
            Month-on-Month Dividend Report ({scopeLabel})
          </Text>
          <ScrollView horizontal showsHorizontalScrollIndicator>
            <View>
              <View style={[styles.tableRow, styles.tableHeader]}>
                <Text style={[styles.colMonth, styles.th]}>Month</Text>
                <Text style={[styles.colNum, styles.th]}>Received</Text>
                <Text style={[styles.colNum, styles.th]}>Forecast</Text>
                <Text style={[styles.colNum, styles.th]}>Total</Text>
                <Text style={[styles.colNum, styles.th]}>MoM</Text>
                <Text style={[styles.colPct, styles.th]}>YoY</Text>
              </View>
              {momRows.map((row) => (
                <View key={row.monthIndex} style={styles.tableRow}>
                  <Text style={[styles.colMonth, { color: theme.textPrimary, fontWeight: '700' }]}>
                    {row.label}
                  </Text>
                  <Text style={[styles.colNum, { color: '#059669' }]}>{money(row.received)}</Text>
                  <Text style={[styles.colNum, { color: '#6366f1' }]}>{money(row.expected)}</Text>
                  <Text style={[styles.colNum, { color: theme.textPrimary, fontWeight: '700' }]}>
                    {money(row.total)}
                  </Text>
                  <Text style={[styles.colNum, styles.tdMuted]}>{row.momPct}</Text>
                  <Text style={[styles.colPct, styles.tdMuted]}>{row.yoyPct}</Text>
                </View>
              ))}
              {!activeMonth && (
                <View style={[styles.tableRow, styles.tableTotal]}>
                  <Text style={[styles.colMonth, { color: theme.textPrimary, fontWeight: '800' }]}>
                    Total
                  </Text>
                  <Text style={[styles.colNum, { color: '#059669', fontWeight: '800' }]}>
                    {money(momTotals.totalReceived)}
                  </Text>
                  <Text style={[styles.colNum, { color: '#6366f1', fontWeight: '800' }]}>
                    {money(momTotals.totalExpected)}
                  </Text>
                  <Text style={[styles.colNum, { color: theme.textPrimary, fontWeight: '800' }]}>
                    {money(momTotals.grandTotal)}
                  </Text>
                  <Text style={[styles.colNum, styles.tdMuted]}>—</Text>
                  <Text style={[styles.colPct, { color: theme.textPrimary, fontWeight: '700' }]}>
                    {momTotals.yoyPct}
                  </Text>
                </View>
              )}
            </View>
          </ScrollView>
        </View>

        {/* Dividend Calendar Matrix (All Years) */}
        {historyMatrix.length > 0 && (
          <View style={cardStyle}>
            <Text style={[styles.cardTitle, { color: theme.textPrimary }]}>
              Dividend Calendar Matrix (All Years)
            </Text>
            <ScrollView horizontal showsHorizontalScrollIndicator>
              <View>
                <View style={[styles.tableRow, styles.tableHeader]}>
                  <Text style={[styles.colYear, styles.th]}>Year</Text>
                  {SHORT_MONTHS.map((m) => (
                    <Text key={m} style={[styles.colCell, styles.th]}>
                      {m}
                    </Text>
                  ))}
                  <Text style={[styles.colNum, styles.th]}>Total</Text>
                </View>
                {historyMatrix.map((row) => (
                  <View key={row.year} style={styles.tableRow}>
                    <Text style={[styles.colYear, { color: theme.textPrimary, fontWeight: '800' }]}>
                      {row.year}
                    </Text>
                    {row.months.map((m, i) => (
                      <Text key={i} style={[styles.colCell, styles.tdMuted]}>
                        {m.total > 0 ? m.total.toFixed(0) : '—'}
                      </Text>
                    ))}
                    <Text style={[styles.colNum, { color: theme.textPrimary, fontWeight: '800' }]}>
                      {money(row.annualTotal)}
                    </Text>
                  </View>
                ))}
              </View>
            </ScrollView>
          </View>
        )}

        {/* Detailed Breakdown Sections */}
        {detailed && (
          <>
            {diversification.byHolding.length > 0 && (
              <View style={cardStyle}>
                <Text style={[styles.cardTitle, { color: theme.textPrimary }]}>
                  Portfolio Allocation by Holding ({diversification.byHolding.length})
                </Text>
                {diversification.byHolding.map((h) => (
                  <View key={h.ticker} style={styles.listRow}>
                    <View style={styles.listLeft}>
                      <Text style={[styles.listTicker, { color: theme.textPrimary }]}>
                        {h.ticker}
                      </Text>
                      <Text style={styles.listSub} numberOfLines={1}>
                        {h.name} · {h.sector} · {h.quantity.toFixed(2)} shs
                      </Text>
                    </View>
                    <View style={styles.listRight}>
                      <Text style={[styles.listValue, { color: theme.textPrimary }]}>
                        {money(h.marketValue)}
                      </Text>
                      <Text style={styles.listSub}>{h.weightPct.toFixed(1)}%</Text>
                    </View>
                  </View>
                ))}
              </View>
            )}

            {previousYears.length > 0 && (
              <View style={cardStyle}>
                <Text style={[styles.cardTitle, { color: theme.textPrimary }]}>
                  Previous Years Dividend Calendar Summary
                </Text>
                {previousYears.map((row) => (
                  <View key={row.year} style={styles.listRow}>
                    <View style={styles.listLeft}>
                      <Text style={[styles.listTicker, { color: theme.textPrimary }]}>
                        {row.year}
                      </Text>
                      <Text style={styles.listSub} numberOfLines={1}>
                        {row.payoutCount} payouts · {row.activeMonths}/12 mos
                        {row.topPayers.length > 0 ? ` · ${row.topPayers.join(', ')}` : ''}
                      </Text>
                    </View>
                    <Text style={[styles.listValue, { color: '#059669' }]}>
                      {money(row.annualReceived)}
                    </Text>
                  </View>
                ))}
              </View>
            )}

            <View style={cardStyle}>
              <Text style={[styles.cardTitle, { color: theme.textPrimary }]}>
                Period Dividends ({periodDividends.length})
              </Text>
              {periodDividends.length === 0 ? (
                <Text style={styles.emptySmall}>No dividend events in {periodLabel}.</Text>
              ) : (
                periodDividends.slice(0, 50).map((d, idx) => (
                  <View key={`${d.external_id || d.ticker}-${idx}`} style={styles.listRow}>
                    <View style={styles.listLeft}>
                      <Text style={[styles.listTicker, { color: theme.textPrimary }]}>
                        {formatTicker(d.ticker)}
                      </Text>
                      <Text style={styles.listSub}>
                        {d.payment_date} · {d.status}
                      </Text>
                    </View>
                    <Text
                      style={[
                        styles.listValue,
                        { color: d.status === 'RECEIVED' ? '#059669' : '#6366f1' },
                      ]}
                    >
                      +{money(d.amount || 0)}
                    </Text>
                  </View>
                ))
              )}
            </View>

            <View style={cardStyle}>
              <Text style={[styles.cardTitle, { color: theme.textPrimary }]}>
                Period Transactions ({periodTransactions.length})
              </Text>
              {periodTransactions.length === 0 ? (
                <Text style={styles.emptySmall}>No transactions in {periodLabel}.</Text>
              ) : (
                periodTransactions.slice(0, 50).map((t, idx) => (
                  <View key={`${t.external_id || t.type}-${idx}`} style={styles.listRow}>
                    <View style={styles.listLeft}>
                      <Text style={[styles.listTicker, { color: theme.textPrimary }]}>
                        {t.type}
                        {t.ticker ? ` · ${formatTicker(t.ticker)}` : ''}
                      </Text>
                      <Text style={styles.listSub}>
                        {(t.date || '').slice(0, 10)}
                        {t.quantity ? ` · ${t.quantity.toFixed(2)} shs` : ''}
                      </Text>
                    </View>
                    <Text style={[styles.listValue, { color: theme.textPrimary }]}>
                      {money(Math.abs(t.total_amount || 0))}
                    </Text>
                  </View>
                ))
              )}
            </View>
          </>
        )}
      </ScrollView>

      {/* Year Picker */}
      <Modal
        visible={yearPickerOpen}
        transparent
        animationType="fade"
        onRequestClose={() => setYearPickerOpen(false)}
      >
        <Pressable style={styles.modalBackdrop} onPress={() => setYearPickerOpen(false)}>
          <View style={[styles.sheet, { backgroundColor: theme.cardBg, borderColor: theme.cardBorder }]}>
            {availablePeriods.years.map((y) => (
              <TouchableOpacity
                key={y}
                onPress={() => {
                  setYear(y);
                  setYearPickerOpen(false);
                }}
                style={styles.sheetOption}
              >
                <Text
                  style={[
                    styles.sheetOptionText,
                    { color: theme.textPrimary },
                    y === year && styles.sheetOptionActive,
                  ]}
                >
                  {y}
                </Text>
                {y === year && (
                  <MaterialCommunityIcons name="check" size={16} color={theme.accent} />
                )}
              </TouchableOpacity>
            ))}
          </View>
        </Pressable>
      </Modal>

      {/* Month Picker */}
      <Modal
        visible={monthPickerOpen}
        transparent
        animationType="fade"
        onRequestClose={() => setMonthPickerOpen(false)}
      >
        <Pressable style={styles.modalBackdrop} onPress={() => setMonthPickerOpen(false)}>
          <View style={[styles.sheet, { backgroundColor: theme.cardBg, borderColor: theme.cardBorder }]}>
            <ScrollView style={{ maxHeight: 340 }}>
              {monthsForYear.map((m) => (
                <TouchableOpacity
                  key={m}
                  onPress={() => {
                    setMonth(m);
                    setMonthPickerOpen(false);
                  }}
                  style={styles.sheetOption}
                >
                  <Text
                    style={[
                      styles.sheetOptionText,
                      { color: theme.textPrimary },
                      m === activeMonth && styles.sheetOptionActive,
                    ]}
                  >
                    {FULL_MONTHS[m - 1]}
                  </Text>
                  {m === activeMonth && (
                    <MaterialCommunityIcons name="check" size={16} color={theme.accent} />
                  )}
                </TouchableOpacity>
              ))}
            </ScrollView>
          </View>
        </Pressable>
      </Modal>
    </>
  );
};

const styles = StyleSheet.create({
  container: { flex: 1 },
  content: { padding: 16, paddingBottom: 32, gap: 12 },
  header: { gap: 6 },
  headerTitleRow: { flexDirection: 'row', alignItems: 'center', gap: 6 },
  pageTitle: { fontSize: 22, fontWeight: '800' },
  pageSubtitle: { fontSize: 12, color: '#64748b' },
  exportRow: { flexDirection: 'row', gap: 8, marginTop: 6 },
  secondaryBtn: {
    flex: 1,
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'center',
    gap: 6,
    paddingVertical: 10,
    borderRadius: 12,
    borderWidth: 1,
  },
  secondaryBtnText: { fontSize: 13, fontWeight: '700' },
  primaryBtn: {
    flex: 1,
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'center',
    gap: 6,
    paddingVertical: 10,
    borderRadius: 12,
  },
  primaryBtnText: { fontSize: 13, fontWeight: '700', color: '#ffffff' },
  card: {
    borderRadius: 16,
    padding: 16,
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
  },
  cardTitle: { fontSize: 15, fontWeight: '800', marginBottom: 10 },
  controlsRow: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', gap: 8 },
  summaryDetailedRow: {
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'space-between',
    marginTop: 10,
    gap: 8,
    flexWrap: 'wrap',
  },
  periodBadges: { flexDirection: 'row', alignItems: 'center', gap: 8, flex: 1 },
  badge: { paddingHorizontal: 8, paddingVertical: 3, borderRadius: 999 },
  badgeTextWhite: { color: '#ffffff', fontSize: 10, fontWeight: '800' },
  modeHint: { fontSize: 11, color: '#64748b', flexShrink: 1 },
  segment: {
    flexDirection: 'row',
    borderRadius: 10,
    borderWidth: 1,
    overflow: 'hidden',
  },
  segmentBtn: { paddingHorizontal: 10, paddingVertical: 6 },
  segmentBtnDark: { backgroundColor: '#1e293b' },
  segmentText: { fontSize: 12, fontWeight: '600', color: '#64748b' },
  segmentTextActive: { color: '#ffffff', fontWeight: '700' },
  pickerBtn: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: 4,
    paddingHorizontal: 10,
    paddingVertical: 6,
    borderRadius: 10,
    borderWidth: 1,
  },
  pickerText: { fontSize: 12, fontWeight: '700' },
  statGrid: { flexDirection: 'row', flexWrap: 'wrap', gap: 8 },
  statCard: { width: '48.5%', borderRadius: 14, padding: 12 },
  statLabel: { fontSize: 10, fontWeight: '700', color: '#94a3b8', textTransform: 'uppercase' },
  statValue: { fontSize: 16, fontWeight: '800', marginTop: 4 },
  metricsRow: { flexDirection: 'row', justifyContent: 'space-between' },
  metricItem: { flex: 1 },
  metricValue: { fontSize: 17, fontWeight: '800', marginTop: 2 },
  allocRow: { marginBottom: 10 },
  allocTop: { flexDirection: 'row', justifyContent: 'space-between', alignItems: 'center', marginBottom: 4 },
  allocLeft: { flexDirection: 'row', alignItems: 'center', gap: 6, flex: 1, marginRight: 8 },
  dot: { width: 8, height: 8, borderRadius: 4 },
  allocName: { fontSize: 12, fontWeight: '600', flexShrink: 1 },
  allocRight: { fontSize: 12, fontWeight: '700' },
  allocTrack: { height: 7, backgroundColor: '#f1f5f9', borderRadius: 999, overflow: 'hidden' },
  allocFill: { height: '100%', borderRadius: 999 },
  streamTotals: { flexDirection: 'row', gap: 16, marginBottom: 12 },
  streamText: { fontSize: 12, color: '#64748b' },
  streamRec: { color: '#059669', fontWeight: '800' },
  streamExp: { color: '#6366f1', fontWeight: '800' },
  barsContainer: {
    flexDirection: 'row',
    height: 112,
    alignItems: 'flex-end',
    justifyContent: 'space-between',
    gap: 4,
  },
  barCol: { flex: 1, alignItems: 'center' },
  barTrack: {
    width: 14,
    height: 90,
    backgroundColor: '#f1f5f9',
    borderRadius: 4,
    justifyContent: 'flex-end',
    overflow: 'hidden',
  },
  barFill: { width: '100%' },
  barLabel: { fontSize: 9, color: '#94a3b8', marginTop: 4, fontWeight: '600' },
  tableRow: {
    flexDirection: 'row',
    alignItems: 'center',
    paddingVertical: 6,
    borderBottomWidth: 1,
    borderBottomColor: '#f1f5f9',
  },
  tableHeader: { borderBottomColor: '#e2e8f0' },
  tableTotal: { borderTopWidth: 1, borderTopColor: '#cbd5e1', borderBottomWidth: 0, paddingTop: 8 },
  th: { fontSize: 10, fontWeight: '700', color: '#94a3b8', textTransform: 'uppercase' },
  tdMuted: { fontSize: 11, color: '#64748b', textAlign: 'right' },
  colMonth: { width: 52, fontSize: 12 },
  colYear: { width: 44, fontSize: 12 },
  colCell: { width: 38, textAlign: 'right' },
  colNum: { width: 68, fontSize: 11, textAlign: 'right' },
  colPct: { width: 56, fontSize: 11, textAlign: 'right' },
  listRow: {
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'space-between',
    paddingVertical: 8,
    borderBottomWidth: 1,
    borderBottomColor: '#f1f5f9',
  },
  listLeft: { flex: 1, marginRight: 10 },
  listRight: { alignItems: 'flex-end' },
  listTicker: { fontSize: 13, fontWeight: '800' },
  listValue: { fontSize: 13, fontWeight: '800' },
  listSub: { fontSize: 11, color: '#64748b', marginTop: 1 },
  emptySmall: { fontSize: 12, color: '#94a3b8', paddingVertical: 6 },
  modalBackdrop: {
    flex: 1,
    backgroundColor: 'rgba(15, 23, 42, 0.45)',
    alignItems: 'center',
    paddingTop: 120,
  },
  sheet: { width: 220, borderRadius: 14, borderWidth: 1, paddingVertical: 6, elevation: 8 },
  sheetOption: {
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'space-between',
    paddingVertical: 11,
    paddingHorizontal: 16,
  },
  sheetOptionText: { fontSize: 14, fontWeight: '600' },
  sheetOptionActive: { fontWeight: '800' },
});

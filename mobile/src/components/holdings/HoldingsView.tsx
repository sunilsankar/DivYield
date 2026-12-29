import { MaterialCommunityIcons } from '@expo/vector-icons';
import React, { useMemo, useState } from 'react';
import {
  FlatList,
  StyleSheet,
  Switch,
  Text,
  TextInput,
  TouchableOpacity,
  View,
} from 'react-native';
import { useTheme } from '../../context/ThemeContext';
import { ClosedPosition, Holding } from '../../types';
import { formatTicker, StockLogo } from '../common/StockLogo';

interface HoldingsViewProps {
  holdings: Holding[];
  closedPositions?: ClosedPosition[];
}

type SortField = 'value' | 'pnl' | 'ticker' | 'quantity';
type Mode = 'positions' | 'income';

const money = (value: number) => `€${(value || 0).toFixed(2)}`;
const pct = (value: number) => `${(value || 0).toFixed(2)}%`;

export const HoldingsView: React.FC<HoldingsViewProps> = ({
  holdings,
  closedPositions = [],
}) => {
  const { theme, isSketch } = useTheme();
  const [search, setSearch] = useState('');
  const [sortBy, setSortBy] = useState<SortField>('value');
  const [mode, setMode] = useState<Mode>('positions');
  const [showClosed, setShowClosed] = useState(false);

  const totalValue = useMemo(() => {
    return holdings.reduce((acc, h) => acc + h.market_value, 0);
  }, [holdings]);

  const filteredHoldings = useMemo(() => {
    let list = holdings.filter(h => {
      const q = search.toLowerCase().trim();
      if (!q) return true;
      return (
        h.ticker.toLowerCase().includes(q) ||
        (h.name && h.name.toLowerCase().includes(q)) ||
        (h.sector && h.sector.toLowerCase().includes(q))
      );
    });

    list.sort((a, b) => {
      if (sortBy === 'value') return b.market_value - a.market_value;
      if (sortBy === 'pnl') return b.ppl - a.ppl;
      if (sortBy === 'ticker') return a.ticker.localeCompare(b.ticker);
      if (sortBy === 'quantity') return b.quantity - a.quantity;
      return 0;
    });

    return list;
  }, [holdings, search, sortBy]);

  const filteredClosed = useMemo(() => {
    const q = search.toLowerCase().trim();
    if (!q) return closedPositions;
    return closedPositions.filter(
      p =>
        p.ticker.toLowerCase().includes(q) ||
        (p.name && p.name.toLowerCase().includes(q))
    );
  }, [closedPositions, search]);

  const incomeRows = useMemo(() => {
    const q = search.toLowerCase().trim();
    const matches = (ticker: string, name?: string | null) =>
      !q ||
      ticker.toLowerCase().includes(q) ||
      (name && name.toLowerCase().includes(q));

    const open = holdings
      .filter(h => matches(h.ticker, h.name))
      .sort((a, b) => (b.annual_dividend || 0) - (a.annual_dividend || 0));

    if (!showClosed) return open;

    return [
      ...filteredClosed.map(p => ({
        ...p,
        ticker: p.ticker,
        name: p.name,
        quantity: p.shares,
        average_price: p.average_buy_price,
        current_price: p.average_sell_price ?? 0,
        market_value: 0,
        ppl: p.realized_pnl ?? 0,
        dividend_yield: 0,
        annual_dividend: 0,
        currency: p.currency,
        sector: '',
        provider: 'manual',
      }) as unknown as Holding),
      ...open,
    ];
  }, [holdings, filteredClosed, search, showClosed]);

  const renderPosition = ({ item }: { item: Holding }) => {
    const isPos = item.ppl >= 0;
    const invested = item.quantity * item.average_price;
    const pnlPercent = invested > 0 ? (item.ppl / invested) * 100 : 0;
    const weight = totalValue > 0 ? (item.market_value / totalValue) * 100 : 0;

    return (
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
        <View style={styles.topRow}>
          <StockLogo ticker={item.ticker} size={40} />
          <View style={styles.headerInfo}>
            <View style={styles.tickerWeightRow}>
              <Text style={[styles.ticker, { color: theme.textPrimary }]}>{formatTicker(item.ticker)}</Text>
              <Text style={styles.weightBadge}>{weight.toFixed(1)}%</Text>
              {Boolean(item.sector) && (
                <Text style={styles.sectorBadge} numberOfLines={1}>
                  {item.sector}
                </Text>
              )}
            </View>
            <Text style={styles.name} numberOfLines={1}>
              {item.name || formatTicker(item.ticker)}
            </Text>
          </View>
          <View style={styles.valueCol}>
            <Text style={[styles.marketValue, { color: theme.textPrimary }]}>
              {money(item.market_value)}
            </Text>
            <View style={[styles.pnlPill, isPos ? styles.pnlPos : styles.pnlNeg]}>
              <Text style={[styles.pnlText, isPos ? styles.pnlTextPos : styles.pnlTextNeg]}>
                {isPos ? '+' : ''}{money(item.ppl)} ({isPos ? '+' : ''}{pnlPercent.toFixed(1)}%)
              </Text>
            </View>
          </View>
        </View>

        <View style={styles.detailsRow}>
          <Text style={styles.detailText}>
            {item.quantity.toLocaleString()} shs @ {money(item.average_price)}
          </Text>
          <View style={styles.rightDetails}>
            {item.dividend_yield && item.dividend_yield > 0 ? (
              <Text style={styles.yieldText}>
                Yield: {pct(item.dividend_yield)} •{' '}
              </Text>
            ) : null}
            <Text style={styles.priceText}>
              Curr: {money(item.current_price)}
            </Text>
          </View>
        </View>
      </View>
    );
  };

  // Income view: one row per position, laid out like the desktop table but
  // stacked so it fits a phone screen.
  const renderIncome = ({ item }: { item: Holding }) => {
    const closedPos = item as unknown as ClosedPosition;
    const closed = closedPos.realized_pnl !== undefined;
    const invested = item.quantity * item.average_price;
    const growth: number | null = closed
      ? closedPos.realized_pnl_percent
      : invested > 0
        ? (item.ppl / invested) * 100
        : 0;
    const weight = totalValue > 0 ? (item.market_value / totalValue) * 100 : 0;
    const yieldOnCost = invested > 0 ? ((item.annual_dividend || 0) / invested) * 100 : 0;
    const isPos = growth !== null && growth >= 0;

    return (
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
        <View style={styles.topRow}>
          <StockLogo ticker={item.ticker} size={36} />
          <View style={styles.headerInfo}>
            <View style={styles.tickerWeightRow}>
              <Text style={[styles.ticker, { color: theme.textPrimary }]}>{formatTicker(item.ticker)}</Text>
              {closed && (
                <View style={styles.closedBadge}>
                  <Text style={styles.closedBadgeText}>Closed</Text>
                </View>
              )}
            </View>
            <Text style={styles.name} numberOfLines={1}>
              {item.name || formatTicker(item.ticker)}
            </Text>
          </View>
          <View style={styles.valueCol}>
            <Text style={[styles.incomeValue, { color: theme.textPrimary }]}>
              {closed
                ? closedPos.realized_pnl === null
                  ? '-'
                  : money(closedPos.realized_pnl)
                : money(item.annual_dividend || 0)}
            </Text>
            <Text style={styles.incomeLabel}>
              {closed ? 'Realised' : `Yield ${pct(item.dividend_yield || 0)}`}
            </Text>
          </View>
        </View>

        <View style={styles.statRow}>
          <Stat label="Shares" value={item.quantity.toLocaleString()} />
          <Stat
            label="Growth"
            value={growth === null ? '-' : `${isPos ? '+' : ''}${pct(growth)}`}
            color={growth === null ? '#64748b' : isPos ? '#059669' : '#dc2626'}
          />
          <Stat label="Portfolio" value={pct(weight)} />
          <Stat label="Value" value={money(item.market_value)} />
          <Stat label="Avg Buy" value={money(item.average_price)} />
          <Stat label="YOC" value={closed ? '-' : pct(yieldOnCost)} />
        </View>
      </View>
    );
  };

  const renderClosedCard = (p: ClosedPosition) => {
    const realized = p.realized_pnl;
    const retPct = p.realized_pnl_percent;
    const isPos = realized !== null && realized >= 0;

    return (
      <View
        key={`closed-${p.ticker}`}
        style={[
          styles.card,
          {
            backgroundColor: theme.cardBg,
            borderColor: theme.cardBorder,
            borderWidth: isSketch ? 2 : 1,
          },
        ]}
      >
        <View style={styles.topRow}>
          <StockLogo ticker={p.ticker} size={40} />
          <View style={styles.headerInfo}>
            <View style={styles.tickerWeightRow}>
              <Text style={[styles.ticker, { color: theme.textPrimary }]}>
                {formatTicker(p.ticker)}
              </Text>
              <View style={styles.closedBadge}>
                <Text style={styles.closedBadgeText}>Closed</Text>
              </View>
              {Boolean(p.closed_at) && (
                <Text style={styles.weightBadge}>{p.closed_at!.slice(0, 10)}</Text>
              )}
            </View>
            <Text style={styles.name} numberOfLines={1}>
              {p.name || formatTicker(p.ticker)}
            </Text>
          </View>
          <View style={styles.valueCol}>
            <Text style={[styles.marketValue, { color: theme.textPrimary }]}>
              {realized === null ? '-' : `${isPos ? '+' : ''}${money(realized)}`}
            </Text>
            {retPct !== null && (
              <View style={[styles.pnlPill, isPos ? styles.pnlPos : styles.pnlNeg]}>
                <Text style={[styles.pnlText, isPos ? styles.pnlTextPos : styles.pnlTextNeg]}>
                  {isPos ? '+' : ''}{retPct.toFixed(1)}%
                </Text>
              </View>
            )}
          </View>
        </View>

        <View style={styles.detailsRow}>
          <Text style={styles.detailText}>
            Buy: {money(p.average_buy_price)} • Sell:{' '}
            {p.average_sell_price === null ? '-' : money(p.average_sell_price)}
          </Text>
          <Text style={styles.priceText}>Cost: {money(p.cost_basis)}</Text>
        </View>
      </View>
    );
  };

  return (
    <View style={[styles.container, { backgroundColor: theme.background }]}>
      {/* Positions / Income toggle */}
      <View style={styles.segmentRow}>
        <View
          style={[
            styles.segment,
            {
              backgroundColor: isSketch ? '#faf7f2' : '#ffffff',
              borderColor: theme.cardBorder,
              borderWidth: isSketch ? 2 : 1,
            },
          ]}
        >
          {(['positions', 'income'] as Mode[]).map(m => (
            <TouchableOpacity
              key={m}
              style={[
                styles.segmentItem,
                mode === m && { backgroundColor: theme.accent, borderColor: theme.accent },
              ]}
              onPress={() => setMode(m)}
            >
              <Text style={[styles.segmentText, mode === m && styles.segmentTextActive]}>
                {m === 'positions' ? 'Positions' : 'Income'}
              </Text>
            </TouchableOpacity>
          ))}
        </View>
      </View>

      {/* Search Bar */}
      <View style={styles.searchRow}>
        <View
          style={[
            styles.searchBar,
            {
              backgroundColor: isSketch ? '#faf7f2' : '#ffffff',
              borderColor: theme.cardBorder,
              borderWidth: isSketch ? 2 : 1,
            },
          ]}
        >
          <MaterialCommunityIcons name="magnify" size={20} color="#94a3b8" />
          <TextInput
            style={[styles.searchInput, { color: theme.textPrimary }]}
            placeholder={mode === 'income' ? 'Filter positions...' : 'Search holdings or sectors...'}
            placeholderTextColor="#94a3b8"
            value={search}
            onChangeText={setSearch}
            clearButtonMode="while-editing"
          />
        </View>
      </View>

      {/* Show Closed Positions Switch */}
      <View style={styles.switchRow}>
        <Text style={[styles.sortLabel, { color: theme.textSecondary }]}>
          Show Closed Positions ({closedPositions.length})
        </Text>
        <Switch
          value={showClosed}
          onValueChange={setShowClosed}
          trackColor={{ false: '#cbd5e1', true: theme.accent }}
          thumbColor="#ffffff"
        />
      </View>

      {mode === 'income' ? (
        <FlatList
          data={incomeRows}
          keyExtractor={(item, idx) =>
            `${(item as unknown as ClosedPosition).realized_pnl !== undefined ? 'closed' : 'open'}-${item.ticker}-${idx}`
          }
          renderItem={renderIncome}
          contentContainerStyle={styles.listContent}
          ListEmptyComponent={
            <View style={styles.emptyContainer}>
              <Text style={styles.emptyText}>No matching positions found</Text>
            </View>
          }
        />
      ) : (
        <>
          {/* Sort Chips */}
          <View style={styles.sortRow}>
            <Text style={styles.sortLabel}>Sort:</Text>
            {(['value', 'pnl', 'ticker', 'quantity'] as SortField[]).map(f => (
              <TouchableOpacity
                key={f}
                style={[
                  styles.sortChip,
                  {
                    backgroundColor: isSketch ? '#faf7f2' : '#ffffff',
                    borderColor: theme.cardBorder,
                    borderWidth: 1,
                  },
                  sortBy === f && {
                    backgroundColor: theme.accent,
                    borderColor: theme.accent,
                  },
                ]}
                onPress={() => setSortBy(f)}
              >
                <Text
                  style={[
                    styles.sortChipText,
                    sortBy === f && styles.sortChipTextActive,
                  ]}
                >
                  {f === 'value' ? 'Value' : f === 'pnl' ? 'Return' : f === 'ticker' ? 'Name' : 'Shares'}
                </Text>
              </TouchableOpacity>
            ))}
          </View>

          <FlatList
            data={filteredHoldings}
            keyExtractor={item => item.ticker}
            renderItem={renderPosition}
            contentContainerStyle={styles.listContent}
            ListHeaderComponent={
              showClosed ? (
                <View style={styles.closedSection}>
                  <Text style={styles.sectionLabel}>
                    CLOSED POSITIONS ({filteredClosed.length})
                  </Text>
                  {filteredClosed.length === 0 ? (
                    <Text style={styles.closedEmptyText}>
                      {closedPositions.length === 0
                        ? 'No closed positions found in transaction history.'
                        : 'No closed positions match your filter.'}
                    </Text>
                  ) : (
                    filteredClosed.map(renderClosedCard)
                  )}
                  <Text style={[styles.sectionLabel, styles.openSectionLabel]}>
                    OPEN HOLDINGS ({filteredHoldings.length})
                  </Text>
                </View>
              ) : null
            }
            ListEmptyComponent={
              showClosed && filteredClosed.length > 0 ? null : (
                <View style={styles.emptyContainer}>
                  <Text style={styles.emptyText}>No matching holdings found</Text>
                </View>
              )
            }
          />
        </>
      )}
    </View>
  );
};

const Stat = ({
  label,
  value,
  color,
}: {
  label: string;
  value: string;
  color?: string;
}) => (
  <View style={styles.stat}>
    <Text style={styles.statLabel}>{label}</Text>
    <Text style={[styles.statValue, color ? { color } : null]}>{value}</Text>
  </View>
);

const styles = StyleSheet.create({
  container: {
    flex: 1,
  },
  segmentRow: {
    paddingHorizontal: 16,
    paddingTop: 12,
    paddingBottom: 4,
  },
  segment: {
    flexDirection: 'row',
    borderRadius: 12,
    padding: 3,
    gap: 4,
  },
  segmentItem: {
    flex: 1,
    alignItems: 'center',
    paddingVertical: 7,
    borderRadius: 9,
    borderWidth: 1,
    borderColor: 'transparent',
  },
  segmentText: {
    fontSize: 12,
    fontWeight: '700',
    color: '#64748b',
  },
  segmentTextActive: {
    color: '#ffffff',
  },
  searchRow: {
    paddingHorizontal: 16,
    paddingTop: 8,
    paddingBottom: 8,
  },
  searchBar: {
    flexDirection: 'row',
    alignItems: 'center',
    borderRadius: 12,
    paddingHorizontal: 12,
    height: 44,
  },
  searchInput: {
    flex: 1,
    marginLeft: 8,
    fontSize: 14,
  },
  sortRow: {
    flexDirection: 'row',
    alignItems: 'center',
    paddingHorizontal: 16,
    paddingBottom: 10,
    gap: 8,
  },
  switchRow: {
    flexDirection: 'row',
    alignItems: 'center',
    justifyContent: 'space-between',
    paddingHorizontal: 16,
    paddingBottom: 8,
  },
  closedSection: {
    gap: 10,
    marginBottom: 4,
  },
  sectionLabel: {
    fontSize: 11,
    fontWeight: '700',
    letterSpacing: 0.6,
    color: '#64748b',
  },
  openSectionLabel: {
    marginTop: 6,
  },
  closedEmptyText: {
    fontSize: 12,
    color: '#94a3b8',
    paddingVertical: 8,
  },
  sortLabel: {
    fontSize: 12,
    fontWeight: '600',
    color: '#64748b',
  },
  sortChip: {
    paddingHorizontal: 10,
    paddingVertical: 4,
    borderRadius: 8,
  },
  sortChipText: {
    fontSize: 11,
    fontWeight: '600',
    color: '#64748b',
  },
  sortChipTextActive: {
    color: '#ffffff',
  },
  listContent: {
    paddingHorizontal: 16,
    paddingBottom: 32,
    gap: 10,
  },
  card: {
    borderRadius: 16,
    padding: 14,
    elevation: 2,
    shadowColor: '#000',
    shadowOffset: { width: 0, height: 1 },
    shadowOpacity: 0.05,
    shadowRadius: 3,
  },
  topRow: {
    flexDirection: 'row',
    alignItems: 'center',
  },
  headerInfo: {
    flex: 1,
    marginLeft: 12,
    marginRight: 8,
  },
  tickerWeightRow: {
    flexDirection: 'row',
    alignItems: 'center',
    gap: 6,
    flexWrap: 'wrap',
  },
  ticker: {
    fontSize: 15,
    fontWeight: '800',
  },
  weightBadge: {
    fontSize: 10,
    fontWeight: '700',
    color: '#64748b',
    backgroundColor: '#f1f5f9',
    paddingHorizontal: 5,
    paddingVertical: 1,
    borderRadius: 4,
  },
  sectorBadge: {
    fontSize: 9,
    fontWeight: '700',
    color: '#0369a1',
    backgroundColor: '#e0f2fe',
    paddingHorizontal: 5,
    paddingVertical: 1,
    borderRadius: 4,
    maxWidth: 90,
  },
  closedBadge: {
    backgroundColor: '#e2e8f0',
    paddingHorizontal: 5,
    paddingVertical: 1,
    borderRadius: 4,
  },
  closedBadgeText: {
    fontSize: 9,
    fontWeight: '700',
    color: '#64748b',
  },
  name: {
    fontSize: 12,
    color: '#64748b',
    marginTop: 2,
  },
  valueCol: {
    alignItems: 'flex-end',
  },
  marketValue: {
    fontSize: 15,
    fontWeight: '800',
  },
  incomeValue: {
    fontSize: 15,
    fontWeight: '800',
  },
  incomeLabel: {
    fontSize: 10,
    fontWeight: '600',
    color: '#64748b',
    marginTop: 2,
  },
  pnlPill: {
    marginTop: 3,
    paddingHorizontal: 6,
    paddingVertical: 2,
    borderRadius: 6,
  },
  pnlPos: {
    backgroundColor: '#ecfdf5',
  },
  pnlNeg: {
    backgroundColor: '#fef2f2',
  },
  pnlText: {
    fontSize: 10,
    fontWeight: '700',
  },
  pnlTextPos: {
    color: '#059669',
  },
  pnlTextNeg: {
    color: '#dc2626',
  },
  detailsRow: {
    flexDirection: 'row',
    justifyContent: 'space-between',
    marginTop: 10,
    paddingTop: 8,
    borderTopWidth: 1,
    borderTopColor: '#f1f5f9',
  },
  detailText: {
    fontSize: 11,
    color: '#64748b',
  },
  rightDetails: {
    flexDirection: 'row',
    alignItems: 'center',
  },
  yieldText: {
    fontSize: 11,
    fontWeight: '700',
    color: '#059669',
  },
  priceText: {
    fontSize: 11,
    fontWeight: '600',
    color: '#475569',
  },
  statRow: {
    flexDirection: 'row',
    flexWrap: 'wrap',
    marginTop: 10,
    paddingTop: 8,
    borderTopWidth: 1,
    borderTopColor: '#f1f5f9',
  },
  stat: {
    width: '33.33%',
    paddingVertical: 3,
  },
  statLabel: {
    fontSize: 9,
    fontWeight: '700',
    color: '#94a3b8',
    textTransform: 'uppercase',
  },
  statValue: {
    fontSize: 12,
    fontWeight: '700',
    color: '#0f172a',
  },
  emptyContainer: {
    padding: 32,
    alignItems: 'center',
  },
  emptyText: {
    color: '#94a3b8',
    fontSize: 14,
  },
});

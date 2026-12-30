export interface HealthStatus {
  status: "ok" | "degraded" | "error";
  app: string;
  version?: string;
  database: string;
  timestamp: string;
  latencyMs?: number;
  log_path?: string;
  diagnostics_enabled?: boolean;
  log_exists?: boolean;
}

export interface UpdateCheckResult {
  current_version: string;
  latest_version?: string | null;
  update_available: boolean;
  release_url?: string | null;
  release_name?: string | null;
  download_url?: string | null;
}

export interface Holding {
  id: number;
  ticker: string;
  name: string;
  shares: number;
  avgPrice: number;
  currentPrice: number;
  marketValue: number;
  unrealizedGain: number;
  unrealizedGainPercent: number;
  dividendYield: number;
  annualDividend: number;
  sector: string;
  currency: string;
}

export interface ApiHolding {
  id: number;
  provider: string;
  external_id?: string | null;
  ticker: string;
  name: string;
  isin?: string | null;
  currency: string;
  quantity: number;
  average_price: number;
  current_price: number;
  market_value: number;
  unrealized_gain: number;
  unrealized_gain_percent: number;
  sector?: string | null;
  industry?: string | null;
  dividend_yield?: number;
  annual_dividend?: number;
  payout_frequency?: string | null;
  updated_at?: string | null;
}

export type HoldingItem = ApiHolding;

export interface HoldingsApiResponse {
  holdings: ApiHolding[];
  count: number;
  total_market_value: number;
  currency: string;
}

export interface PortfolioSummary {
  total_value: number;
  holdings_value: number;
  total_invested: number;
  unrealized_pnl: number;
  unrealized_pnl_percent: number;
  free_cash: number;
  total_cash: number;
  currency: string;
  holdings_count: number;
  last_synced?: string | null;
}

export interface Transaction {
  id: number;
  date: string;
  ticker: string;
  type: string;
  quantity: number;
  price: number;
  amount: number;
  fees: number;
  currency: string;
  external_id?: string | null;
  source: string;
  notes?: string | null;
  synced_at?: string | null;
}

export interface TransactionsApiResponse {
  transactions: Transaction[];
  total_count: number;
  limit: number;
  offset: number;
}

export interface ApiDividendItem {
  id: number;
  ticker: string;
  company_name?: string | null;
  declaration_date?: string | null;
  ex_dividend_date?: string | null;
  record_date?: string | null;
  payment_date?: string | null;
  amount: number;
  currency: string;
  source: string;
  status: string;
  external_id?: string | null;
  updated_at?: string | null;
}

export interface DividendsApiResponse {
  dividends: ApiDividendItem[];
  total_amount: number;
  currency: string;
  count: number;
}

export interface DividendEvent {
  id: number;
  ticker: string;
  name: string;
  exDate: string;
  payDate: string;
  amountPerShare: number;
  totalAmount: number;
  currency: string;
  status: "RECEIVED" | "EXPECTED";
}

export interface MonthlyDividend {
  month: string;
  received: number;
  expected?: number;
}

export interface SectorAllocation {
  sector: string;
  value: number;
  percentage: number;
  color: string;
}

export interface Trading212Status {
  configured: boolean;
  environment?: "live" | "demo" | string;
  masked_key?: string | null;
  status: "connected" | "disconnected" | "invalid_credentials" | "access_denied" | "rate_limited" | "error" | "untested";
  last_checked?: string | null;
  error_message?: string | null;
  account_currency?: string | null;
}

export interface Preferences {
  base_currency: string;
  account_currency: string;
  account_currency_source: "trading212" | "preference" | "default" | string;
  supported_base_currencies: string[];
  diagnostics_enabled?: boolean;
  log_path?: string;
  log_exists?: boolean;
}

export interface ConnectionsResponse {
  trading212: Trading212Status;
}

export interface ConnectionTestResult {
  status: string;
  environment?: string;
  account_currency?: string;
  permissions?: {
    account_data?: boolean;
    metadata?: boolean;
    orders_execute?: boolean;
  };
  warning?: string | null;
  message?: string;
}

export interface SyncResult {
  success: boolean;
  status: string;
  message: string;
  holdings_count?: number;
  orders_count?: number;
  transactions_count?: number;
  dividends_count?: number;
  account_currency?: string;
  free_cash?: number;
  total_cash?: number;
  last_synced?: string | null;
  error?: string | null;
}

export interface ConcentrationItem {
  name: string;
  ticker: string;
  value: number;
  percentage: number;
  warning: boolean;
}

export interface SectorConcentrationItem {
  sector: string;
  value: number;
  percentage: number;
  count: number;
  warning: boolean;
  holdings: ExposureHolding[];
}

export interface ExposureHolding {
  ticker: string;
  name: string;
  value: number;
  percentage: number;
}

export interface FrequencyItem {
  frequency: string;
  count: number;
  annual_amount: number;
  percentage: number;
}

export interface IncomeByHoldingItem {
  ticker: string;
  name: string;
  annual_dividend: number;
  yield_percent: number;
  percentage_of_total_income: number;
}

export interface AnalyticsOverview {
  total_portfolio_value: number;
  total_invested: number;
  total_unrealized_pnl: number;
  total_unrealized_pnl_percent: number;
  total_annual_dividend: number;
  portfolio_yield: number;
  yield_on_cost: number;
  top1_concentration: number;
  top3_concentration: number;
  top5_concentration: number;
  single_stock_warnings: string[];
  sector_warnings: string[];
  holdings_concentration: ConcentrationItem[];
  sector_breakdown: SectorConcentrationItem[];
  frequency_breakdown: FrequencyItem[];
  income_by_holding: IncomeByHoldingItem[];
}

export interface ProjectionYearItem {
  year: number;
  portfolio_value: number;
  annual_dividend: number;
  monthly_dividend: number;
  cumulative_dividends: number;
  yield_on_cost: number;
}

export interface ProjectionsResponse {
  initial_value: number;
  initial_annual_dividend: number;
  dividend_growth_rate: number;
  dividend_reinvestment: boolean;
  annual_contribution: number;
  years: number;
  projections: ProjectionYearItem[];
}

export interface HistoricalAnnualGrowthItem {
  year: number;
  received_amount: number;
  growth_rate_percent?: number | null;
}

export interface GrowthBucketAsset {
  ticker: string;
  name: string;
  growth_percent: number;
  annual_dividend: number;
  market_value: number;
}

export interface GrowthBucketItem {
  bucket: string;
  count: number;
  percentage: number;
  color: string;
  assets: GrowthBucketAsset[];
}

export interface PortfolioYearlyGrowthItem {
  years_ago: number;
  year_label: string;
  period_start: string;
  period_end: string;
  growth_percent?: number | null;
  asset_count: number;
}

export interface DividendGrowthResponse {
  years: HistoricalAnnualGrowthItem[];
  cagr_percent?: number | null;
  dividend_growth_1y_percent?: number | null;
  dividend_growth_5y_percent?: number | null;
  growth_1y_assets_count?: number;
  growth_5y_assets_count?: number;
  yearly_per_share_growth?: PortfolioYearlyGrowthItem[];
  assets_breakdown_5y?: GrowthBucketItem[];
  assets_breakdown_1y?: GrowthBucketItem[];
}

export interface NetherlandsTaxData {
  jurisdiction: string;
  tax_year: number;
  status: string;
  source_data_date: string;
  assumptions: string[];
  total_assets: number;
  total_investments: number;
  total_cash: number;
  tax_free_allowance: number;
  taxable_assets: number;
  deemed_return_investments: number;
  deemed_return_cash: number;
  total_deemed_return: number;
  effective_return_rate: number;
  taxable_benefit: number;
  tax_rate: number;
  estimated_tax_liability: number;
  withholding_tax_credit: number;
  estimated_net_liability: number;
  is_below_threshold: boolean;
  total_dividends_received?: number;
}

export interface TaxRuleItem {
  year: number;
  savings_rate: number;
  investments_rate: number;
  tax_free_threshold_single: number;
  tax_free_threshold_partner: number;
  tax_rate: number;
  status: string;
}

export interface TaxRulesData {
  jurisdiction: string;
  supported_years: number[];
  rules: TaxRuleItem[];
}

export type NetherlandsTaxResult = NetherlandsTaxData;
export type TaxRulesResponse = TaxRulesData;
export type ProjectionsResult = ProjectionsResponse;
export type DividendGrowthResult = DividendGrowthResponse;

export interface CashInterestItem {
  id: number;
  source: string;
  period_start: string;
  period_end: string;
  average_balance: number;
  annual_rate: number;
  interest_earned: number;
  notes?: string | null;
  created_at?: string | null;
}

export interface CashInterestResponse {
  periods: CashInterestItem[];
  total_interest_ytd: number;
}

export interface DiversificationMetric {
  name: string;
  score: number;
  status: "excellent" | "good" | "moderate" | "poor";
  description: string;
}

export interface GeographicExposureItem {
  region: string;
  value: number;
  percentage: number;
  holdings_count: number;
  holdings: ExposureHolding[];
}

export interface IncomeRiskItem {
  ticker: string;
  name: string;
  capital_percentage: number;
  income_percentage: number;
  risk_level: "high" | "moderate" | "balanced";
}

export interface DiversificationRecommendation {
  type: "warning" | "caution" | "positive";
  title: string;
  message: string;
}

export interface DiversificationResponse {
  overall_score: number;
  rating: string;
  hhi_index: number;
  effective_holdings: number;
  total_holdings_count: number;
  total_sectors_count: number;
  top1_concentration: number;
  top5_concentration: number;
  top10_concentration: number;
  metrics: DiversificationMetric[];
  sectors: SectorConcentrationItem[];
  geographic_exposure: GeographicExposureItem[];
  income_risks: IncomeRiskItem[];
  recommendations: DiversificationRecommendation[];
}

export interface PlannerHoldingRecommendation {
  ticker: string;
  name: string;
  current_shares: number;
  current_price: number;
  annual_dividend: number;
  dividend_yield: number;
  payout_frequency: string;
  payout_amount_per_share: number;
  shares_to_fill_gap: number;
  capital_needed: number;
}

export interface MissingDaySuggestion {
  day: number;
  date_str: string;
  credited_date_display: string;
  payout_date_display: string;
  ticker: string;
  name: string;
  dividend_yield: number;
  payout_frequency: string;
  payout_amount_per_share: number;
  current_price: number;
  currency: string;
  is_verified_t212: boolean;
  instrument_type: string;
  source: string;
}

export interface PlannerMonth {
  month: string;
  month_name: string;
  total_amount: number;
  received_amount: number;
  expected_amount: number;
  is_gap: boolean;
  gap_amount: number;
  recommendations: PlannerHoldingRecommendation[];
  missing_days_count: number;
  missing_day_suggestions: MissingDaySuggestion[];
}

export interface IncomePlannerResponse {
  monthly_average: number;
  total_annual_income: number;
  currency: string;
  gap_months_count: number;
  months: PlannerMonth[];
}

export interface FutureInvestmentCandidate {
  ticker: string;
  name: string;
  instrument_type: string;
  typical_days: number[];
  frequency: string;
  payout_months: number[];
  dividend_yield: number;
  annual_dividend: number;
  current_price: number;
  currency: string;
  payout_amount_per_share: number;
  last_validated: string;
  last_dividend_date: string;
}

export interface FutureInvestmentCandidatesResponse {
  candidates: FutureInvestmentCandidate[];
  count: number;
  last_synced: string | null;
  is_syncing: boolean;
}

export interface FutureInvestmentDiscoveryStatus {
  is_syncing: boolean;
  processed: number;
  total: number;
  step_message: string | null;
  last_result: { success: boolean; message: string; added?: number; total?: number } | null;
  last_synced: string | null;
  count: number;
}



export interface ReportHolding {
  ticker: string;
  name: string;
  quantity: number;
  price: number;
  market_value: number;
  sector: string;
  currency: string;
}

export interface ReportDividend {
  ticker: string;
  payment_date: string;
  amount: number;
  currency: string;
}

export interface ReportTransaction {
  date: string;
  type: string;
  ticker: string | null;
  quantity: number;
  price: number;
  amount: number;
  fees: number;
  currency: string;
  notes: string | null;
}

export interface ReportGroupBreakdown {
  name: string;
  value: number;
  weight: number;
  holdings: string[];
}

export interface ReportMonthlyDividend {
  month: string;
  received: number;
}

export interface ReportSummary {
  value_at_period_end: number;
  deposits: number;
  withdrawals: number;
  buys: number;
  sells: number;
  fees: number;
  dividends_received: number;
  interest_received: number;
}

export interface ReportDiversification {
  by_sector: ReportGroupBreakdown[];
  by_country: ReportGroupBreakdown[];
  top_5_weight: number;
  hhi: number;
  holding_count: number;
}

export interface ReportData {
  period: string;
  period_label: string;
  as_of: string;
  coverage: string;
  missing_history: string[];
  summary: ReportSummary;
  dividends: ReportDividend[];
  transactions: ReportTransaction[];
  holdings_at_end: ReportHolding[];
  diversification: ReportDiversification;
  monthly_dividends: ReportMonthlyDividend[];
}

export interface ReportPeriodsResponse {
  years: string[];
  months: string[];
}

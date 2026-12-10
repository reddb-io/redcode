//! RedDB Data Kit components for structured data.

mod charts;
mod json_tree;
mod kpi_card;
mod plot;
mod table;
mod table_explorer;
mod tree;

pub use crate::{SeriesRole, Table, TableCell, TableError};
pub use charts::{
    BarCategory, BarChart, ChartCurve, ChartSize, Histogram, Sparkline, SparklineVariant,
    TimeSeries, TimeSeriesDataset, TimeSeriesPoint,
};
pub use json_tree::{JsonTree, JsonTreeError};
pub use kpi_card::{KpiCard, KpiPolarity};
pub use table::{
    DataColumn, DataTable, DataTableEdit, DataTableEvent, DataTableQuery, SortDirection,
};
pub use table_explorer::{ExplorerError, ExplorerRecord, TableExplorer};
pub use tree::{TreeNode, TreeView};

mod metric_strip;
pub use metric_strip::MetricStrip;

mod breakdown_bar;
pub use breakdown_bar::{BreakdownBar, BreakdownItem};

mod dashboard_filters;
pub use dashboard_filters::DashboardFilters;

mod dashboard_period;
pub use dashboard_period::{DashboardPeriod, DashboardPeriodFilter, HourCycle, PeriodPreset, PERIOD_PRESETS};

mod charts_ext;
mod diagrams;
mod explorers;
mod viewers;

pub use charts_ext::{
    Candle, Candlestick, ChartSlice, CompositeChart, DonutChart, Gantt, GanttTask, GeoMap,
    Heatmap, MatrixHeatmap, MetricChart, PieChart, ProjectionChart, Quadrant, Radar, Sankey,
    Scatter, Treemap, Waterfall,
};
pub use diagrams::{
    Diagram, EntityRelationship, ExplodedLayers, Graph, IsometricBlock, IsometricScene,
    ObjectStack, PanZoomViewport, SceneViewport, SchemaDiagram, SequenceDiagram, WorkflowDiagram,
};
pub use explorers::{
    DeveloperPanel, DeveloperRequestInspector, DiffExplorer, EventSeriesExplorer, GraphExplorer,
    KeyValueExplorer, QueueExplorer, QueueView, RecordDiff, StatsExplorer, StatusBreakdown,
    VectorExplorer,
};
pub use viewers::{
    ActivityTimeline, CodeField, DocumentViewer, EventLog, HexViewer, StateGrid, TerminalSession,
    TraceWaterfall, VirtualList, XmlTree,
};

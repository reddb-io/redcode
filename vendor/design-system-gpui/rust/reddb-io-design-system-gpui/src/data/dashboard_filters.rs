/// Dashboard-scoped draft and applied queries. Keep this in the owning view or a shared Entity.
pub struct DashboardFilters<T> {
    initial: T,
    draft: T,
    applied: T,
}

impl<T: Clone> DashboardFilters<T> {
    /// Sets the initial query restored by clear.
    pub fn new(initial: T) -> Self {
        Self {
            draft: initial.clone(),
            applied: initial.clone(),
            initial,
        }
    }
    /// Values currently displayed in the filter controls.
    pub fn draft(&self) -> &T {
        &self.draft
    }
    /// Query shared by the active results.
    pub fn applied(&self) -> &T {
        &self.applied
    }
    /// Changes only the draft until the next apply.
    pub fn edit(&mut self, query: T) {
        self.draft = query;
    }
    /// Commits the complete draft as one query.
    pub fn apply(&mut self) {
        self.applied = self.draft.clone();
    }
    /// Restores both views of the query to their initial values.
    pub fn clear(&mut self) {
        self.draft = self.initial.clone();
        self.apply();
    }
}

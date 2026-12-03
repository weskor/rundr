//! What the window keeps beside the model of each Change view (`rundr_change::Change::views`), one piece for each feature that draws the view: the Walkthrough's (the diagram placed in the stage and its pan,
//! the Read layout's page, the documents of the excerpts), the Overview's, Review's code view (the documents of the diff), and the zoom of the diagrams in prose, which the Overview and the Read layout share.
//! All of it is derived from the model, or measured by the last frame, and none of it is read by the model but through [`rundr_change::Views`].

#[derive(Default)]
pub struct Views {
    /// The Walkthrough's: what its two layouts measured and placed, and the documents of its excerpts (`rundr-feature-walkthrough`).
    pub walk: rundr_feature_walkthrough::View,
    /// The Overview page: the row with the cursor, the section the keys went to and where the last frame drew the page.
    pub overview: rundr_feature_overview::State,
    /// The zoom of each diagram drawn from a fence of a step's narration or the description (see `mermaid_view`).
    pub mermaid: rundr_ui::mermaid_view::Panes,
    /// Review's: the code view's own copy of the diff and what it is brought up to date with (`rundr-feature-review`).
    pub review: rundr_feature_review::codeview::State,
}

impl rundr_change::Views for Views {
    fn wpm(&self) -> f64 {
        super::seams::wpm()
    }

    /// What was worked out for the last walkthrough (the placed diagram, how tall its stage has to be, the narration's spans, the pan) is dropped.
    fn forget_walkthrough(&mut self) {
        self.walk.forget();
    }
}

impl rundr_feature_walkthrough::WalkViews for Views {
    fn walk(&self) -> &rundr_feature_walkthrough::View {
        &self.walk
    }

    fn walk_mut(&mut self) -> &mut rundr_feature_walkthrough::View {
        &mut self.walk
    }

    fn mermaid(&self) -> &rundr_ui::mermaid_view::Panes {
        &self.mermaid
    }

    fn mermaid_mut(&mut self) -> &mut rundr_ui::mermaid_view::Panes {
        &mut self.mermaid
    }

    fn dwell_secs(&self) -> f64 {
        super::seams::dwell_secs()
    }
}

impl rundr_feature_review::ReviewViews for Views {
    fn review(&self) -> &rundr_feature_review::codeview::State {
        &self.review
    }

    fn review_mut(&mut self) -> &mut rundr_feature_review::codeview::State {
        &mut self.review
    }

    fn seams_allowed(&self) -> bool {
        crate::scenes::seams_allowed()
    }

    fn overview_has_cursor(&self) -> bool {
        self.overview.cursor.is_some()
    }

    fn clear_overview_cursor(&mut self) {
        self.overview.cursor = None;
    }
}

impl rundr_feature_overview::OverviewViews for Views {
    fn overview(&self) -> &rundr_feature_overview::State {
        &self.overview
    }

    fn overview_mut(&mut self) -> &mut rundr_feature_overview::State {
        &mut self.overview
    }

    fn mermaid(&self) -> &rundr_ui::mermaid_view::Panes {
        &self.mermaid
    }
}

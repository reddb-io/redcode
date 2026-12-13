import type { HomeScrollController } from "../scroll"
import type { HomeSessionSearchController } from "./search"
import type { HomeSessionsController } from "./controller"
import { HomeSessionsView } from "./view"
import { Show } from "solid-js"

export function HomeSessions(props: {
  sessions: HomeSessionsController
  search: HomeSessionSearchController
  scroll: HomeScrollController
}) {
  return (
    <Show when={props.sessions.session.server()}>
      {(server) => (
        <HomeSessionsView
          language={props.sessions.copy.language}
          dashboard={props.sessions.data.dashboard}
          groups={props.sessions.data.groups()}
          loading={props.sessions.data.loading()}
          archived={props.sessions.data.archived()}
          onToggleArchived={props.sessions.data.toggleArchived}
          onArchiveSession={props.sessions.session.archive}
          desktop={props.sessions.platform.desktop}
          location={props.sessions.location.value}
          onRevealLocations={props.sessions.location.sync}
          showProjectName={props.sessions.session.showProjectName()}
          server={server()}
          canCreateSession={props.sessions.session.canCreate()}
          searchValue={props.search.query.value()}
          searchPlaceholder={props.search.query.placeholder()}
          searchOpen={props.search.query.open()}
          searchLoading={props.search.result.loading()}
          searchFailed={props.search.result.failed()}
          searchResults={props.search.result.list()}
          searchActive={props.search.result.active()}
          searchNoResultsLabel={props.search.result.noResultsLabel()}
          titleOpacity={props.scroll.header.titleOpacity}
          isOpenTab={props.sessions.tab.isOpen}
          onCreateSession={props.sessions.session.create}
          onOpenSession={props.sessions.session.open}
          onRenameSession={props.sessions.session.rename}
          onGroupSession={props.sessions.session.group}
          onOpenWindow={props.sessions.session.openWindow}
          onExportSession={props.sessions.session.export}
          onDeleteSession={props.sessions.session.showDelete}
          isPinned={props.sessions.session.pinned}
          onTogglePin={props.sessions.session.togglePin}
          onSetContent={props.scroll.header.setContent}
          onSetHeader={props.scroll.header.setHeader}
          onSetSearchRoot={props.search.element.setRoot}
          onSetSearchInput={props.search.element.setInput}
          onSetSearchList={props.search.element.setList}
          onSearchFocus={props.search.query.focus}
          onSearchInput={props.search.query.input}
          onSearchClose={props.search.query.close}
          onSearchMove={props.search.result.move}
          onSearchSelectActive={props.search.result.selectActive}
          onSearchHighlight={props.search.result.highlight}
          onSearchSelect={props.search.result.select}
        />
      )}
    </Show>
  )
}

use kay::{World, ActorSystem, TypedID};
use ::construction::ConstructionID;
use ::{PlanHistory, PlanResult, Gesture, Project, GestureID, PrototypeID, VersionedGesture,
PlanningLogic};
use compact::{CVec, CHashMap};
use cb_util::random::{Uuid, uuid};
use cb_util::log::{error, info};
const LOG_T: &str = "Planning";

pub mod interaction;
use self::interaction::PlanManagerUIState;
pub mod ui;

#[derive(Copy, Clone, Hash, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub struct ProjectID(pub Uuid);

impl ProjectID {
    pub fn new() -> ProjectID {
        ProjectID(uuid())
    }
}

#[derive(Compact, Clone)]
//#[derive(Clone)]
pub struct PlanManager<Logic: PlanningLogic + 'static> {
    id: PlanManagerID<Logic>,
    master_plan: PlanHistory<Logic::GestureIntent>,
    master_result: PlanResult<Logic::PrototypeKind>,
    projects: CHashMap<ProjectID, Project<Logic::GestureIntent>>,
    implemented_projects: CHashMap<ProjectID, Project<Logic::GestureIntent>>,
    ui_state: PlanManagerUIState<Logic>,
    pending_permission: Option<ProjectID>,
    pending_project: CVec<Project<Logic::GestureIntent>>,
    queued_implementations: CVec<ProjectID>,
}

//mod compact_workaround;

impl<Logic: PlanningLogic + 'static> PlanManager<Logic> {
    pub fn spawn(id: PlanManagerID<Logic>, _: &mut World) -> PlanManager<Logic> {
        PlanManager {
            id,
            master_plan: PlanHistory::new(),
            master_result: PlanResult::new(),
            projects: CHashMap::new(),
            implemented_projects: CHashMap::new(),
            ui_state: PlanManagerUIState::new(),
            pending_permission: None, pending_project: CVec::new(), queued_implementations: CVec::new(),
        }
    }

    pub fn get_current_version_of(
        &self,
        gesture_id: GestureID,
        project_id: ProjectID,
    ) -> &Gesture<Logic::GestureIntent> {
        self.projects
            .get(project_id)
            .expect("Expected project to exist")
            .current_history()
            .iter()
            .rfold(None, |found, step| {
                found.or_else(|| step.gestures.get(gesture_id))
            })
            .into_iter()
            .chain(
                self.master_plan
                    .gestures
                    .get(gesture_id)
                    .map(|VersionedGesture(ref g, _)| g),
            )
            .next()
            .expect("Expected gesture (that point should be added to) to exist!")
    }

    pub fn start_new_project(&mut self, project_id: ProjectID, _: &mut World) {
        if !self.projects.contains_key(project_id) {
            self.projects.insert(project_id, Project::new());
        }
    }

    pub fn implement(&mut self, project_id: ProjectID, world: &mut World) {
        if self.pending_permission.is_some() {
            if self.pending_permission != Some(project_id) && !self.queued_implementations.contains(&project_id) { self.queued_implementations.push(project_id); }
            return;
        }
        let project = match self.projects.remove(project_id) {
            Some(project) => project,
            None => return, // Stale or duplicate direct-construction completion.
        };
        let candidate = project.apply_to(&self.master_plan);
        self.ui_state.invalidate(project_id);

        match Logic::calculate_result(&candidate) {
            Ok(result) => {
                if Logic::request_implementation_permission(project_id, &self.master_result, &result, world) {
                    self.commit_implementation(project_id, project, candidate, result, world);
                } else {
                    self.pending_permission=Some(project_id);
                    self.pending_project.push(project);
                }
            }
            Err(err) => {
                let err_str = match err {
                    ::descartes::AreaError::LeftOver(string) => {
                        format!("Implement Plan Error: {}", string)
                    }
                    _ => format!("Implement Plan Error: {:?}", err),
                };
                error(LOG_T, err_str, self.id, world);
            }
        }
    }

    fn commit_implementation(&mut self,project_id:ProjectID,project:Project<Logic::GestureIntent>,candidate:PlanHistory<Logic::GestureIntent>,result:PlanResult<Logic::PrototypeKind>,world:&mut World){
        self.master_plan=candidate;
        let(actions,new_prototypes)=self.master_result.actions_to(&result);
        ConstructionID::<Logic::PrototypeKind>::global_first(world).implement(actions,new_prototypes,world);
        self.implemented_projects.insert(project_id,project);
        self.master_result=result;self.ui_state.invalidate_all();
    }

    /// The domain has atomically admitted the frozen transaction. No later
    /// master-plan commit can overtake its permission response.
    pub fn complete_implementation_permission(&mut self,project_id:ProjectID,allowed:bool,world:&mut World){
        if self.pending_permission!=Some(project_id){return;}
        self.pending_permission=None;
        if !self.pending_project.is_empty(){
            // CVec::remove decompacts relative pointers before moving the project.
            let project=self.pending_project.remove(0);
            if allowed {
                let candidate=project.apply_to(&self.master_plan);
                match Logic::calculate_result(&candidate){
                    Ok(result)=>self.commit_implementation(project_id,project,candidate,result,world),
                    Err(_)=>error(LOG_T,"Admitted plan no longer calculable",self.id,world),
                }
            }else{error(LOG_T,"Plan rejected: occupied, reserved or pending parking edit",self.id,world);}
        }
        while self.pending_permission.is_none()&&!self.queued_implementations.is_empty(){let next=self.queued_implementations.remove(0);self.implement(next,world);}
    }

    pub fn implement_artificial_project(
        &mut self,
        project: &Project<Logic::GestureIntent>,
        based_on: &CVec<PrototypeID>,
        world: &mut World,
    ) {
        if based_on
            .iter()
            .all(|prototype_id| self.master_result.prototypes.contains_key(*prototype_id))
        {
            let project_id = ProjectID::new();
            self.projects.insert(project_id, project.clone());
            self.implement(project_id, world);
        } else {
            info(
                LOG_T,
                "Tried to implement artificial project based on outdated prototypes",
                self.id,
                world,
            );
        }
    }

    /// Discard just one pending transaction. Never mutate the master history,
    /// construction actors or implemented projects. Unknown IDs are a no-op.
    pub fn discard_project(&mut self, project_id: ProjectID, _: &mut World) {
        discard_pending_project(&mut self.projects, project_id);
        self.ui_state.invalidate(project_id);
    }

}

fn discard_pending_project<GI: ::construction::GestureIntent>(
    projects: &mut CHashMap<ProjectID, Project<GI>>,
    project_id: ProjectID,
) -> bool {
    projects.remove(project_id).is_some()
}

#[cfg(test)]
mod discard_tests {
    use super::*;
    use ::construction::GestureIntent;
    use ::{Plan, Gesture, GestureID};

    #[derive(Compact, Clone, Debug, Serialize, Deserialize)]
    struct TestIntent(u32);
    impl GestureIntent for TestIntent {}

    #[test]
    fn discard_only_requested_pending_project_and_is_idempotent() {
        let abandoned = ProjectID::new();
        let existing = ProjectID::new();
        let untouched = GestureID::new();
        let mut old = Project::new();
        old.set_ongoing_step(Plan::from_gestures(Some((untouched, Gesture::new(TestIntent(42))))));
        old.start_new_step();
        let mut projects: CHashMap<ProjectID, Project<TestIntent>> = CHashMap::new();
        projects.insert(existing, old);
        projects.insert(abandoned, Project::new());
        assert!(discard_pending_project(&mut projects, abandoned));
        assert!(!discard_pending_project(&mut projects, abandoned));
        assert!(!projects.contains_key(abandoned));
        let gesture = &projects.get(existing).unwrap().current_history()[0].gestures
            .get(untouched).unwrap().intent;
        assert_eq!(gesture.0, 42);
    }
}

pub fn setup<Logic: PlanningLogic + 'static>(system: &mut ActorSystem) {
    system.register::<PlanManager<Logic>>();
    auto_setup::<Logic>(system);
    interaction::auto_setup::<Logic>(system);
    ui::auto_setup::<Logic>(system);
}

pub fn spawn<Logic: PlanningLogic + 'static>(world: &mut World) -> PlanManagerID<Logic> {
    PlanManagerID::spawn(world)
}

pub mod kay_auto;
pub use self::kay_auto::*;

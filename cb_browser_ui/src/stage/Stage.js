import React from 'react';
import { vec3, vec4, mat4 } from 'gl-matrix';

export default class Stage extends React.Component {
    constructor(props) {
        super(props);
        this.divRef = React.createRef();
        this.resetPointer = () => {
            this.activeInteractable = null;
            this.dragStart = null;
            this.dragStartProjectedPosition = null;
            this.dragStartDirection = null;
            this.dragButton = null;
            const hovered = this.hoveredInteractable;
            this.hoveredInteractable = null;
            if (hovered && this.lastProjectedCursor) hovered.onEvent({hover:{end:this.lastProjectedCursor}});
            this.lastProjectedCursor = null;
            const drag = this.cameraDrag;
            this.cameraDrag = null;
            const el = this.divRef.current;
            if (el) {
                if (drag && el.hasPointerCapture(drag.id)) el.releasePointerCapture(drag.id);
                el.style.cursor = "default";
            }
            this.props.onCameraPointerReset?.();
        };
    }

    componentDidMount() {
        this.divRef.current.addEventListener("wheel", this.props.onWheel, { passive: false });
        window.addEventListener("blur", this.resetPointer);
        window.addEventListener("genesis-input-reset",this.resetPointer);
        window.addEventListener("pagehide",this.resetPointer);
        document.addEventListener("visibilitychange",this.resetPointer);
    }

    componentWillUnmount() {
        this.divRef.current.removeEventListener("wheel", this.props.onWheel, { passive: false });
        window.removeEventListener("blur", this.resetPointer);
        window.removeEventListener("genesis-input-reset",this.resetPointer);
        window.removeEventListener("pagehide",this.resetPointer);
        document.removeEventListener("visibilitychange",this.resetPointer);
    }

    render() {
        const onMouseDown = e => {
            const { eye, target, verticalFov, width, height } = this.props;
            const elementRect = e.target.getBoundingClientRect();
            const cursorPosition3d = this.projectCursor(e, elementRect);
            this.lastProjectedCursor=cursorPosition3d;

            const maybeInteractableInfo = this.findInteractableBelow(cursorPosition3d);
            if (maybeInteractableInfo) {
                const [newActiveInteractable, projectedPosition, direction] = maybeInteractableInfo;
                this.activeInteractable = newActiveInteractable;
                this.activeInteractable.onEvent({ drag: { start: projectedPosition }, projectedPosition, direction });
                this.dragStart = cursorPosition3d;
                this.dragButton = e.button;
                this.dragStartProjectedPosition = projectedPosition;
                this.dragStartDirection = direction;
            }
        };
        const onMouseMove = e => {
            const elementRect = e.target.getBoundingClientRect();
            const cursorPosition3d = this.projectCursor(e, elementRect);
            this.lastProjectedCursor=cursorPosition3d;

            this.props.cursorMoved && this.props.cursorMoved(cursorPosition3d);

            if (this.activeInteractable) {
                this.activeInteractable.onEvent({
                    drag: {
                        start: this.dragStart,
                        projectedPosition: this.dragStartProjectedPosition,
                        direction: this.dragStartDirection,
                        now: cursorPosition3d,
                        button: this.dragButton,
                    }
                })
            } else {
                const oldHoveredInteractable = this.hoveredInteractable;
                const maybeInteractableInfo = this.findInteractableBelow(cursorPosition3d);
                let stopOldHover = false;

                if (maybeInteractableInfo) {
                    const [newHoveredInteractable, projectedPosition, hoveredDirection] = maybeInteractableInfo;
                    this.hoveredInteractable = newHoveredInteractable;
                    if (!oldHoveredInteractable || oldHoveredInteractable.id !== this.hoveredInteractable.id) {
                        this.hoveredInteractable.onEvent({
                            hover: {
                                start: cursorPosition3d,
                                direction: hoveredDirection,
                                projectedPosition
                            }
                        });
                        stopOldHover = true;
                    } else {
                        this.hoveredInteractable.onEvent({
                            hover: {
                                now: cursorPosition3d,
                                direction: hoveredDirection,
                                projectedPosition
                            }
                        });
                    }
                } else {
                    this.hoveredInteractable=null;
                    stopOldHover = true;
                }

                if (stopOldHover) {
                    oldHoveredInteractable && oldHoveredInteractable.onEvent({ hover: { end: cursorPosition3d } });
                }
            }

            this.props.onMouseMove(e);
        };
        const onMouseUp = e => {
            const elementRect = e.target.getBoundingClientRect();
            const cursorPosition3d = this.projectCursor(e, elementRect);
            this.lastProjectedCursor=cursorPosition3d;

            if (this.activeInteractable) {
                this.activeInteractable.onEvent({
                    drag: {
                        start: this.dragStart,
                        projectedPosition: this.dragStartProjectedPosition,
                        direction: this.dragStartDirection,
                        end: cursorPosition3d,
                        button: e.button === undefined ? this.dragButton : e.button,
                    }
                });
                this.activeInteractable = null;
                this.dragStart = null;
            }
        };

        // Use pointer events for mouse/pen exactly once. Native touch events
        // remain separate so browser/trackpad multi-touch gestures still work.
        const onPointerDown = e => {
            if (e.pointerType === "touch") return;
            if (e.button === 1 || e.button === 2) {
                e.preventDefault();
                if (this.activeInteractable || this.cameraDrag) return;
                const start = this.projectCursor(e, e.currentTarget.getBoundingClientRect());
                this.hoveredInteractable?.onEvent({hover: {end: start}});
                this.hoveredInteractable = null;
                this.cameraDrag = {id:e.pointerId, x:e.clientX, y:e.clientY, mask:e.button === 1 ? 4 : 2};
                e.currentTarget.setPointerCapture(e.pointerId);
                e.currentTarget.style.cursor = "grabbing";
                this.props.onCameraPointerReset?.();
                return;
            }
            if (e.button === 0 && !this.cameraDrag) onMouseDown(e);
        };
        const onPointerMove = e => {
            if (e.pointerType === "touch") return;
            if (this.cameraDrag) {
                if (this.cameraDrag.id !== e.pointerId) return;
                if (!(e.buttons & this.cameraDrag.mask)) { this.resetPointer(); return; }
                const dx = e.clientX - this.cameraDrag.x;
                const dy = e.clientY - this.cameraDrag.y;
                this.cameraDrag.x = e.clientX;
                this.cameraDrag.y = e.clientY;
                if (dx || dy) {
                    if (this.cameraDrag.mask === 4) this.props.onCameraPan(dx, dy);
                    else this.props.onCameraRotate(dx, dy);
                }
                return;
            }
            // A second mouse button pressed during a left drag must not
            // accidentally complete a plan or demolish an object.
            if (e.buttons & 6) {
                if (this.activeInteractable) this.resetPointer();
                return;
            }
            if (this.activeInteractable && !(e.buttons & 1)) this.resetPointer();
            onMouseMove(e);
        };
        const onPointerUp = e => {
            if (e.pointerType === "touch") return;
            if (this.cameraDrag) { this.resetPointer(); return; }
            if (e.button === 0) onMouseUp(e);
            else if (this.activeInteractable) this.resetPointer();
        };

        return React.createElement("div", {
            style: Object.assign({}, this.props.style, {
                width: this.props.width, height: this.props.height,
                userSelect: "none",
                cursor: this.cameraDrag ? "grabbing" : this.activeInteractable
                    ? (this.activeInteractable.cursorActive || "pointer")
                    : (this.hoveredInteractable ? (this.hoveredInteractable.cursorHover || "pointer") : "default")
            }),
            ref: this.divRef,
            onPointerDown,
            onPointerMove,
            onPointerUp,
            onPointerCancel: this.resetPointer,
            onPointerLeave: e=>{if(!this.cameraDrag || !e.currentTarget.hasPointerCapture(this.cameraDrag.id)) this.resetPointer();},
            onLostPointerCapture: e => { if (this.cameraDrag?.id === e.pointerId) this.resetPointer(); },
            onTouchStart: e => onMouseDown(e.changedTouches[0]),
            onTouchMove: e => onMouseMove(e.changedTouches[0]),
            onTouchEnd: e => onMouseUp(e.changedTouches[0]),
            onTouchCancel: this.resetPointer,
            // Prevent native middle-button auto-scroll without dispatching tools.
            onMouseDown: e => { if (e.button === 1) e.preventDefault(); },
            onAuxClick: e => { if (e.button === 1 || e.button === 2) e.preventDefault(); },
            onContextMenu: e => { e.preventDefault(); return false }
        });
    }

    findInteractableBelow(cursorPosition3d) {
        const interactables = [...this.props.interactables];
        interactables.sort((a, b) => b.zIndex - a.zIndex);
        for (let interactable of interactables) {
            if (interactable.shape.type == "circle" && vec3.dist(cursorPosition3d, interactable.shape.center) < interactable.shape.radius) {
                return [interactable, cursorPosition3d, null];
            } else if (interactable.shape.type == "polygon" && cbRustBrowser.point_in_area([cursorPosition3d[0], cursorPosition3d[1]], interactable.shape.area)) {
                return [interactable, cursorPosition3d, null];
            } else if (interactable.shape.type == "path") {
                const maybeProjected = cbRustBrowser.point_close_to_path([cursorPosition3d[0], cursorPosition3d[1]], interactable.shape.path, interactable.shape.maxDistanceRight, interactable.shape.maxDistanceLeft);
                if (maybeProjected) {
                    const [point, projectedPoint, direction] = maybeProjected;
                    return [interactable, [...projectedPoint, 0.0], [...direction, 0.0]];
                }
            } else if (interactable.shape.type == "everywhere") {
                return [interactable, cursorPosition3d, null];
            }
        }

        return null;
    }

    projectCursor(e, elementRect) {
        const cursor2d = [
            e.clientX - elementRect.left,
            e.clientY - elementRect.top
        ];

        return this.props.project2dTo3d(cursor2d);
    }
}
